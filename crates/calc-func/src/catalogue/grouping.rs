//! GROUPBY and PIVOTBY (dc-h9u): the groups of a table's rows by their row fields (and, for
//! PIVOTBY, by their column fields), each group's values aggregated by the function given, a
//! function value (`SUM`, as a file stores `_xleta.SUM`), a LAMBDA, or a row of them (`HSTACK`).
//! Written from Excel's behaviour, measured in Excel 16.0.20527 through COM on 2026-10-30 (60
//! calls over a six-row table; the readings are restated where they decide a rule):
//!
//! - Rows group by equal row fields, text without regard to case (`East` and `east` are one
//!   group, shown as the first spelling met). Groups sort ascending by each row field: numbers,
//!   then text without regard to case, function values by name, then logicals, errors, and blank
//!   fields last.
//! - `field_headers`: omitted, the header row is guessed from the values' first column
//!   (`headers`), and is not shown; 0 no header row; 1 a header
//!   row, not shown; 2 no header row, with `Row Field n` and `Value n` shown; 3 a header row,
//!   shown. Any other is #VALUE!.
//! - `total_depth`: 1 (default) a `Total` row at the end, 0 none, 2 a subtotal row after each group
//!   of the first row field and `Grand Total` at the end (with two row fields or more, else
//!   #VALUE!); a negative depth puts the totals before what they total. `field_relationship` 1
//!   (table) takes no subtotals (depth 2 is #VALUE!).
//! - `sort_order`: each entry a column of the result, negative for descending; with the default
//!   hierarchy each row field keeps its place and takes its direction from the entries (`{2,-1}`
//!   gives the first field descending, the second ascending); an entry past the row fields sorts
//!   the groups by that aggregate, each level of the hierarchy by its totals. 0, or a column past
//!   the result, is #VALUE!.
//! - `filter_array`: a column of the rows' flags (with or without the header row's, which is not
//!   read), or one flag every row takes; another height, a row of them, or none true, is #VALUE!. Each flag is read as IF
//!   reads its condition (`coerce::logical`): a positive subnormal below 2^-1026 is FALSE, the
//!   text TRUE or FALSE in any case is that logical, other text (`"1"` too) is #VALUE!, and an
//!   error is itself (Excel 16.0.20625, sweep280 B12: `=GROUPBY({"a";"b"},{1;2},SUM,0,0,,
//!   VSTACK(1,C3))` with C3 2^-1027 keeps only `a`; fx-fn-d2z-4: `{1;"TRUE";0}` keeps `a` and
//!   `b`, `{1;"false";1}` `a` and `c`, a cell holding the text `1` is #VALUE!).
//! - Each aggregate is the function called with the group's values as a column; a function that
//!   takes two arguments (PERCENTOF) also receives every filtered row's values (PIVOTBY: those its
//!   `relative_to` names). A result that is an array stays in its cell as an array (dc-h9u, Excel
//!   16.0.20527, 2026-10-30: the spilled cell shows #VALUE!, SUM and COUNT of the result count
//!   its elements, INDEX of the cell gives the array). With several functions, a header row names them, and each pairs with a value column (or every function
//!   with the one value column).
//! - Row fields and values of different heights, and a function that is not one, are #VALUE!.
//! - PIVOTBY lays the column fields' groups out across, sorted likewise, with a `Total` column; a
//!   cell no row reaches is blank. With several value columns each column group takes one column
//!   per value, and the `Total` columns are blank. `relative_to` names what a two-argument
//!   function's second argument holds: 0 the column's rows (the default), 1 the row's, 2
//!   every row, 3 the row's rows in the column's parent (the columns sharing all but the last
//!   field it names), 4 the column's rows in the row's parent; a grand total is its own parent.
//!   With several functions the `Total` columns are not blank. Row or column fields left out make
//!   an axis of no fields, one line over every row with no labels and no total.
//! - PIVOTBY's depths (measured 2026-10-30, 15 calls with two and three row fields and two column
//!   fields): depth n (up to the number of fields; a larger one is #VALUE!, and 2 with one field
//!   too) adds a subtotal after each group of the first k fields for each k below n, labelled by
//!   those fields with the rest blank, and labels the grand total `Grand Total` (`Total` at depth
//!   1); a negative depth puts each total before what it totals. A column subtotal's header shows
//!   its fields at their levels and is blank below. With several value columns and one function,
//!   a column subtotal's columns are blank, as the `Total` columns are; with several functions
//!   they are not (measured 2026-10-30, 10 calls with two column fields and two value columns,
//!   depths 2 and -2).

use super::comparison::{self, Want};
use super::information::error_type_number;
use super::kit::{fail, given, grid};
use crate::call::{CallAbandoned, EvalServices, FunctionFault, KernelTask};
use crate::catalogue::FunctionId;
use crate::coerce;
use crate::kernel::{Exit, Site, Step};
use crate::value::{ArrayShape, CalcArray, CalcValue, CoreRef, ExcelText, WorksheetErrorCode};
use std::cmp::Ordering;

type W = WorksheetErrorCode;

use calc_catalogue::ported::grouping::{CODE, ENTRIES as DECLARATIONS};

/// A table argument: its rows of cells.
struct Table {
    rows: Vec<Vec<CalcValue>>,
    cols: usize,
    /// Whether the cells are those of a reference.
    referenced: bool,
}

impl Table {
    fn height(&self) -> usize {
        self.rows.len()
    }

    /// Fields whose data, the rows from `start`, are one cell of a reference that holds an error
    /// are #VALUE! (Excel 16.0.20625, eval1 q1 and q2, A1 #N/A, E1 "Head", E2 #DIV/0!:
    /// `=GROUPBY(A1,1,SUM,0,0)`, `=GROUPBY(A1:A1,1,SUM,0,0)`, `=GROUPBY(E1:E2,C1:C2,SUM,3,0)` and
    /// `=PIVOTBY(D1:D2,E1:E2,C1:C2,SUM,1,0,,0)` are #VALUE!, while `=GROUPBY(VSTACK(A1),1,SUM,0,0)`,
    /// `=GROUPBY(A1:B1,1,SUM,0,0)` and `=GROUPBY(E2:E3,C2:C3,SUM,3,0)` show the error as a key).
    fn fields_from(&self, start: usize) -> Step<()> {
        match &self.rows[start..] {
            [row] if self.referenced && row.len() == 1 && error(&row[0]).is_some() => fail(W::Value),
            _ => Ok(()),
        }
    }
}

/// The error `value` is, a LAMBDA being none.
fn error(value: &CalcValue) -> Option<W> {
    match value.core_ref() {
        CoreRef::Error(code) if value.callable_value().is_none() => Some(code),
        _ => None,
    }
}

/// What an argument of GROUPBY or PIVOTBY is, for [`take`].
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Fields,
    Values,
    /// A whole number: field_headers, a depth, field_relationship, relative_to.
    Whole,
    /// The function, a sort order or the filter.
    Other,
}

/// The arguments taken, in order, before any of them is weighed: the first that is an error, or a
/// reference to one cell holding one, is the answer, as are a number argument that does not
/// convert and values of several areas (#VALUE!); fields that are a cell holding an error wait
/// ([`Table::fields_from`]). Gives the numbers of the number arguments, `None` for one left out.
/// What the arguments then say (a function that is none, a number out of range or not whole, a
/// sort order, heights that differ, fields left out, the flags of a filter) is weighed after, and
/// is #VALUE! (Excel 16.0.20625, eval1 q1 and q2, A1 #DIV/0!, A4 #N/A:
/// `=GROUPBY(1,A1,#N/A,0,0)`, `=GROUPBY(1,1,A1,0,0,,A4)`, `=GROUPBY(1,1,5,1/0,0)`,
/// `=GROUPBY(1,1,SUM,9,0,,TRUE,1/0)` and `=GROUPBY({1;2},{1;2},SUM,0,0,,{TRUE;#N/A},1/0)` are
/// #DIV/0!; `=GROUPBY((A2,A5),1,SUM,0,0,,A4)`, `=GROUPBY(1,1,"x",0,0,,A4)`,
/// `=GROUPBY(1,1,SUM,0,0,{1,#DIV/0!},A4)`, `=GROUPBY(1,1,SUM,0.5,#N/A)` and
/// `=GROUPBY(,1,SUM,0,0,,A4)` #N/A; `=GROUPBY(1,(A2,A5),SUM,0,0,,A4)` and
/// `=GROUPBY(A2:A3,B2:B3,SUM,"x",0,,A4)` #VALUE!; PIVOTBY the same).
fn take(site: &Site<'_>, a: &[CalcValue], roles: &[Role], sv: &mut EvalServices<'_>) -> Step<Vec<Option<f64>>> {
    let mut numbers = vec![None; roles.len()];
    for (index, (&role, value)) in roles.iter().zip(a).enumerate() {
        if value.is_missing() {
            continue;
        }
        if let Some(code) = error(value) {
            return fail(code);
        }
        if let Some(reference) = value.as_reference() {
            match reference.areas() {
                [area] if area.cell_count() == 1 && role != Role::Fields => {
                    if let Some(code) = error(&grid(site, a, index, sv)?.cells[0]) {
                        return fail(code);
                    }
                }
                [_] => {}
                _ if role == Role::Values => return fail(W::Value),
                _ => {}
            }
        }
        if role == Role::Whole {
            // A blank cell is 0, as a number argument reads it; only an argument left out takes the
            // default (Excel 16.0.20625, sweep280 lookup r12 A13 and B-grp:
            // `=GROUPBY(A2:A4,C2:C4,SUM,0,Z1)` over a blank Z1 shows no total,
            // `=GROUPBY(A1:A4,C1:C4,SUM,Z1,0)` takes the header row k as data, while
            // `=GROUPBY(A2:A4,C2:C4,SUM,0,)` shows the total and `=GROUPBY(A1:A4,C1:C4,SUM,,0)` finds
            // the header).
            numbers[index] = Some(match value.core_ref() {
                CoreRef::Empty => 0.0,
                _ => site.whole_number_argument(index, value)?,
            });
        }
    }
    Ok(numbers)
}

fn table(site: &Site<'_>, a: &[CalcValue], index: usize, sv: &mut EvalServices<'_>) -> Step<Table> {
    let (rows, cols, cells) = match a[index].core_ref() {
        CoreRef::Reference(_) => {
            let g = grid(site, a, index, sv)?;
            (g.rows, g.cols, g.cells)
        }
        CoreRef::Array(array) => {
            let shape = array.shape();
            (
                shape.rows,
                shape.cols,
                array.iter_row_major().cloned().collect(),
            )
        }
        CoreRef::Error(code) if a[index].callable_value().is_none() => return fail(code),
        // A table left out is no table (sweep280 B16: `=GROUPBY(,5,SUM,0,0)` is #VALUE!).
        _ if a[index].is_missing() => return fail(W::Value),
        _ => (1, 1, vec![a[index].clone()]),
    };
    if rows == 0 || cols == 0 {
        return fail(W::Value);
    }
    Ok(Table {
        rows: cells.chunks(cols).map(<[CalcValue]>::to_vec).collect(),
        cols,
        referenced: a[index].as_reference().is_some(),
    })
}

/// The function argument: its functions, the name each shows, whether they are laid down, and
/// whether labels were given.
struct Functions {
    list: Vec<CalcValue>,
    names: Vec<CalcValue>,
    down: bool,
    labelled: bool,
}

/// The function argument, one function value or LAMBDA or a small table of them. The functions are
/// its first row, laid across (a value column each), or its first column, laid down (a row each,
/// beside a column of their names), whichever holds only functions, the row when both do and it
/// holds more than one or the table is one row. The row (across) or column (down) after them gives
/// labels that replace their names; further rows or columns are not read. A name is the function's, and a LAMBDA's CUSTOM, numbered when there are several (Excel
/// 16.0.20625, sweep280 filtlam and whole/w6-groupby: `HSTACK(SUM,LAMBDA(x,MAX(x)))` is headed SUM
/// and CUSTOM, `HSTACK(LAMBDA(..),SUM,LAMBDA(..))` CUSTOM1, SUM and CUSTOM2; `VSTACK(SUM,MAX)` gives
/// each group a SUM row and a MAX row; `HSTACK(SUM,1)` one row per group labelled 1,
/// `VSTACK(SUM,1)` one column headed 1, and `HSTACK(1,SUM)` is #VALUE!).
fn functions(a: &[CalcValue], index: usize) -> Step<Functions> {
    let value = &a[index];
    let callable = |f: &CalcValue| f.callable_value().is_some();
    let (list, labels, down) = match value.core_ref() {
        _ if callable(value) => (vec![value.clone()], None, false),
        CoreRef::Array(array) => {
            let shape = array.shape();
            let cell = |r: usize, c: usize| array.get(r, c).expect("a cell of the array").clone();
            let row = |r: usize| (0..shape.cols).map(|c| cell(r, c)).collect::<Vec<_>>();
            let column = |c: usize| (0..shape.rows).map(|r| cell(r, c)).collect::<Vec<_>>();
            let across = row(0).iter().all(callable);
            let down = column(0).iter().all(callable);
            if across && (!down || shape.cols > 1 || shape.rows == 1) {
                (row(0), (shape.rows > 1).then(|| row(1)), false)
            } else if down {
                (column(0), (shape.cols > 1).then(|| column(1)), true)
            } else {
                return fail(W::Value);
            }
        }
        CoreRef::Error(code) => return fail(code),
        _ => return fail(W::Value),
    };
    let lambdas = list.iter().filter(|f| is_lambda(f)).count();
    let mut lambda = 0;
    let names = match &labels {
        Some(labels) => labels.clone(),
        None => list
            .iter()
            .map(|f| match is_lambda(f) {
                true if lambdas == 1 => text("CUSTOM"),
                true => {
                    lambda += 1;
                    text(&format!("CUSTOM{lambda}"))
                }
                false => function_name(f),
            })
            .collect(),
    };
    Ok(Functions { list, names, down, labelled: labels.is_some() })
}

/// The functions of argument `index` for `values`: with the values left out there is nothing to
/// aggregate, and the argument is not weighed (Excel 16.0.20625, eval1 q5:
/// `=GROUPBY({1;2},,5,0,0)` and `=GROUPBY({1;2},,HSTACK(SUM,1),0,0)` are 1, 2, with no row of
/// names).
fn functions_for(values: &Table, a: &[CalcValue], index: usize) -> Step<Functions> {
    if values.cols == 0 {
        return Ok(Functions { list: Vec::new(), names: Vec::new(), down: false, labelled: false });
    }
    functions(a, index)
}

/// Whether a function value is a LAMBDA rather than a named function.
fn is_lambda(f: &CalcValue) -> bool {
    f.callable_value().is_some_and(|c| c.summary() == "LAMBDA")
}

/// The rows of a result whose functions are laid down: the first `headers` rows keep their `lead`
/// label cells, a blank under the names, and the first cell of each run of `per` value cells; every
/// other row becomes `per` rows, the `i`th with the row's labels, the name of pair `i` and the
/// `i`th cell of each run. With `columns`, the name of each pair's value column follows the
/// function's name, and the header rows hold a blank there too.
fn laid_down(
    rows: Vec<Vec<CalcValue>>,
    headers: usize,
    lead: usize,
    per: usize,
    names: &[CalcValue],
    columns: Option<&[CalcValue]>,
) -> Vec<Vec<CalcValue>> {
    let mut out = Vec::new();
    for (at, row) in rows.into_iter().enumerate() {
        let (labels, cells) = row.split_at(lead);
        let pick = |i: usize| cells.chunks(per).map(move |run| run[i].clone());
        if at < headers {
            let blanks = 1 + usize::from(columns.is_some());
            out.push(labels.iter().cloned().chain(std::iter::repeat_n(text(""), blanks)).chain(pick(0)).collect());
            continue;
        }
        for (i, name) in names.iter().enumerate().take(per) {
            let column = columns.map(|columns| columns[i].clone());
            out.push(labels.iter().cloned().chain([name.clone()]).chain(column).chain(pick(i)).collect());
        }
    }
    out
}

/// A number argument [`take`] gave, #VALUE! when it is not whole.
fn whole(number: Option<f64>) -> Step<Option<i64>> {
    match number {
        Some(n) if n.fract() != 0.0 || !n.is_finite() => fail(W::Value),
        _ => Ok(number.map(|n| n as i64)),
    }
}

/// The sort entries of argument `index` (one value, an array, or the cells of a reference): whole
/// numbers other than 0. An entry is read only as a number: anything else, text, a logical, a
/// LAMBDA or an error held among them, is #VALUE!, though the header and depth arguments take text
/// and logicals (Excel 16.0.20625, fx-fn-d2z-1: `..,SUM,0,0,"-1")` and `..,SUM,0,0,TRUE)` are #VALUE!,
/// while `..,SUM,0,"1")` and `..,SUM,0,TRUE)` show the total; eval1 q4: with {1,#DIV/0!}, {#DIV/0!,1},
/// `VSTACK(A1)` and A1:A2 over #DIV/0!, `LAMBDA(x,x)`, a blank cell or a union #VALUE!). An order
/// that is one error is the answer before this ([`take`]).
fn sort_entries(site: &Site<'_>, a: &[CalcValue], index: usize, sv: &mut EvalServices<'_>) -> Step<Vec<i64>> {
    let Some(value) = a.get(index).filter(|value| !value.is_missing()) else {
        return Ok(Vec::new());
    };
    let cells: Vec<CalcValue> = match value.core_ref() {
        CoreRef::Array(array) => array.iter_row_major().cloned().collect(),
        CoreRef::Reference(_) => grid(site, a, index, sv)?.cells,
        _ => vec![value.clone()],
    };
    cells
        .iter()
        .map(|cell| match cell.core_ref() {
            CoreRef::Number(n) if !cell.is_excel_overflow() && n != 0.0 && n.fract() == 0.0 && n.is_finite() => {
                Ok(n as i64)
            }
            _ => fail(W::Value),
        })
        .collect()
}

/// The columns a sort order names, by number from 1 (negative descending): the `fields` row (or
/// column) fields, then the `shown` value columns. Each is named at most once, and a value
/// column only alone; anything else is #VALUE! (Excel 16.0.20625, sweep280 whole/w4-shape and
/// w5-sort, with one or two fields and one or two value columns: GROUPBY's `{2,-1}`, `{-1,2}` over
/// two fields and `{-3}` are sorted, while `{1,-3}`, `{-2,-1,3}`, `{1,1}`, `{2,-2}` and `{1,2}` over one
/// field are #VALUE!, as are PIVOTBY's `{-1;2}` and 3 with one field and one value column).
///
/// Values left out still count as the one column after the fields, which sorts nothing (eval1 q4 and
/// q5: `=GROUPBY({1;2},,SUM,0,0,2)` and `..,-2)` are 1, 2, `..,3)` and `..,{1,2})` #VALUE!). Gives the
/// entries that sort.
fn named_columns(entries: Vec<i64>, fields: usize, shown: usize) -> Step<Vec<i64>> {
    let width = fields + shown.max(1);
    let named: Vec<usize> = entries.iter().map(|e| e.unsigned_abs() as usize).collect();
    let beyond = named.iter().any(|&column| column > width);
    let value_beside_other = named.len() > 1 && named.iter().any(|&column| column > fields);
    let twice = (1..named.len()).any(|at| named[..at].contains(&named[at]));
    if beyond || value_beside_other || twice {
        return fail(W::Value);
    }
    if shown == 0 {
        return Ok(entries.into_iter().filter(|entry| entry.unsigned_abs() as usize <= fields).collect());
    }
    Ok(entries)
}

/// The rows the filter keeps, of `count` data rows (`all` rows with the header row). `one_for_all`: one flag may stand
/// for every row. It may only where the fields and the values have one column each and there is no header row; otherwise
/// it is as any other wrong height, #VALUE!, for TRUE, {TRUE} and a cell alike (Excel 16.0.20729, sets
/// fuzz-20270101T1955 and -b: `=GROUPBY(B1:B3,D1:D3,SUM,0,0,,TRUE)` keeps all three rows, with B1:C3, with D1:E3 or with
/// field_headers 1 or 3 it is #VALUE!, and PIVOTBY the same).
fn filter(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    count: usize,
    all: usize,
    one_for_all: bool,
    sv: &mut EvalServices<'_>,
) -> Step<Vec<bool>> {
    let Some(value) = a.get(index) else {
        return Ok(vec![true; count]);
    };
    if value.is_missing() {
        return Ok(vec![true; count]);
    }
    // The flags are matched to the rows by their height first: one flag a data row, or one a row
    // with the header row (whose flag is not read), or one row of them, which every row takes;
    // any other height is #VALUE!. The flags are then read in order, each as IF reads its
    // condition, and one that is no logical, an error among them, is #VALUE!; they must be one
    // column (Excel 16.0, sweep280 cfr2 fx-fn-uc5-6, six rows East 50, 40, 5, West 30, 1, 2: K2 TRUE
    // alone keeps every row, K2:K3 is #VALUE!, TRUE, "1", #N/A, ... #VALUE!, and with a header row
    // #N/A over six TRUE keeps every row; B16: `=GROUPBY(D2:D4,E2:E4,SUM,0,0,,{TRUE,FALSE,TRUE})` is
    // #VALUE!; eval1 q1 and q2: over four rows `{TRUE;#DIV/0!;TRUE;FALSE}`, `{#N/A}`, `VSTACK(A4)`
    // with A4 #N/A and `LAMBDA(x,x)` are #VALUE!). A filter that is one error is the answer before
    // this ([`take`]).
    let t = table(site, a, index, sv)?;
    let rows = if t.height() == count {
        &t.rows[..]
    } else if t.height() == all {
        &t.rows[all - count..]
    } else if t.height() == 1 && one_for_all {
        &t.rows[..]
    } else {
        return fail(W::Value);
    };
    let mut flags = Vec::with_capacity(rows.len());
    for cell in rows.iter().flatten() {
        // An array or a reference held in a cell is no flag.
        flags.push(match cell.core_ref() {
            CoreRef::Error(_) | CoreRef::Array(_) | CoreRef::Reference(_) => return fail(W::Value),
            _ => site.argument(index, coerce::logical(cell))?,
        });
    }
    if t.cols != 1 {
        return fail(W::Value);
    }
    let keep = if rows.len() == count { flags } else { vec![flags[0]; count] };
    if !keep.iter().any(|k| *k) {
        return fail(W::Value);
    }
    Ok(keep)
}

/// The kind of a blank field, last in the group order.
const BLANK: u8 = 7;

/// The rank of a field's kind in the group order: numbers, text, function values, logicals, arrays
/// held in a cell, references held in one, errors, blanks, the order XMATCH and SORT give the kinds
/// ([`super::lookup::callable_order`]) (Excel 16.0.20625, eval1 q5, four groups whose LAMBDA gives
/// {25,1}, #N/A, TRUE and "z", sorted by it: "z", TRUE, the array, #N/A, and -2 the reverse; q6, {25,1} beside a held A1:A2 in
/// either order: -2 puts the reference first; q4: held references of any cells tie).
fn kind(value: &CalcValue) -> u8 {
    if value.callable_value().is_some() {
        return 2;
    }
    match value.core_ref() {
        CoreRef::Number(_) => 0,
        CoreRef::Text(_) => 1,
        CoreRef::Logical(_) => 3,
        CoreRef::Array(_) => 4,
        CoreRef::Reference(_) => 5,
        CoreRef::Error(_) => 6,
        _ => BLANK,
    }
}

/// The order of two fields. Function values are told apart and ordered by name, as SORT and
/// UNIQUE take them, every LAMBDA one (Excel 16.0.20625, fx-fn-d2z-1:
/// `=GROUPBY(VSTACK(SUM,MAX,SUM),B2:B4,SUM,0,0)` over 1, 2, 4 gives a MAX group of 2 then a SUM
/// group of 5, each key shown as #CALC!, and `=GROUPBY(VSTACK("a",SUM,"a"),..)` the text first).
fn order(site: &Site<'_>, x: &CalcValue, y: &CalcValue) -> Step<Ordering> {
    match (super::lookup::callable_name(x), super::lookup::callable_name(y)) {
        (Some(a), Some(b)) => return Ok(super::lookup::callable_order(a, b)),
        (Some(_), None) | (None, Some(_)) => return Ok(kind(x).cmp(&kind(y))),
        (None, None) => {}
    }
    match (x.core_ref(), y.core_ref()) {
        (CoreRef::Number(a), CoreRef::Number(b)) => {
            if x.is_excel_overflow() || y.is_excel_overflow() {
                if (!a.is_finite() && !x.is_excel_overflow())
                    || (!b.is_finite() && !y.is_excel_overflow())
                {
                    return Err(site.not_modelled(None));
                }
                comparison::overflow_numbers(site, a, b)
            } else if a.is_finite() && b.is_finite() {
                // Keys are told apart by their exact binary64 values, as SORT orders them (Excel
                // 16.0.20625, sweep280 lookup r12 B-grp: 1, 1+2^-52 and 1+1E-15 are three groups).
                site.binary64()?;
                Ok(a.partial_cmp(&b).unwrap_or(Ordering::Equal))
            } else {
                Err(site.not_modelled(None))
            }
        }
        (CoreRef::Text(a), CoreRef::Text(b)) => {
            comparison::texts(a.utf16_code_units(), b.utf16_code_units(), Want::Order)
                .map_err(|_| site.not_modelled(None))
        }
        (CoreRef::Logical(a), CoreRef::Logical(b)) => Ok(a.cmp(&b)),
        (CoreRef::Error(a), CoreRef::Error(b)) => {
            Ok(error_type_number(a).cmp(&error_type_number(b)))
        }
        (CoreRef::Array(a), CoreRef::Array(b)) => array_order(site, a, b),
        _ => Ok(kind(x).cmp(&kind(y))),
    }
}

/// The order of two arrays held in cells: row by row, each row's elements in turn, a row that
/// starts the other before it, then the fewer rows (Excel 16.0.20625, eval1 q5, sums sorted by
/// their arrays: {4,9,9}, {5;2}, {5,1,1}, {5,3}; {5}, {5;1}, {5,1}, {5,1,1}; {5,2}, {"b",3}, {TRUE,1},
/// {#N/A,9}; q6, foretold: {5;0;9}, {5;1}, {5,1}, {5,1;0,1}; q4: two groups keyed {4;1} each are one).
fn array_order(site: &Site<'_>, x: &CalcArray, y: &CalcArray) -> Step<Ordering> {
    let (a, b) = (x.shape(), y.shape());
    for row in 0..a.rows.min(b.rows) {
        let (Some(left), Some(right)) = (x.row_slice(row), y.row_slice(row)) else {
            return Err(site.not_modelled(None));
        };
        for (u, v) in left.iter().zip(right) {
            let by_element = order(site, u, v)?;
            if by_element.is_ne() {
                return Ok(by_element);
            }
        }
        if a.cols != b.cols {
            return Ok(a.cols.cmp(&b.cols));
        }
    }
    Ok(a.rows.cmp(&b.rows))
}

fn same(site: &Site<'_>, x: &CalcValue, y: &CalcValue) -> Step<bool> {
    match (x.core_ref(), y.core_ref()) {
        (CoreRef::Text(a), CoreRef::Text(b)) => {
            comparison::texts(a.utf16_code_units(), b.utf16_code_units(), Want::Equality)
                .map(Ordering::is_eq)
                .map_err(|_| site.not_modelled(None))
        }
        _ => order(site, x, y).map(Ordering::is_eq),
    }
}

/// The groups of `keys` (one key row per data row, among `rows`): each the first key met and the
/// rows that share it, in the order first met.
fn group(
    site: &Site<'_>,
    keys: &[Vec<CalcValue>],
    rows: &[usize],
) -> Step<Vec<(Vec<CalcValue>, Vec<usize>)>> {
    let mut groups: Vec<(Vec<CalcValue>, Vec<usize>)> = Vec::new();
    for &row in rows {
        let key = &keys[row];
        let mut found = None;
        for (at, (first, _)) in groups.iter().enumerate() {
            let mut equal = true;
            for (x, y) in key.iter().zip(first) {
                if !same(site, x, y)? {
                    equal = false;
                    break;
                }
            }
            if equal {
                found = Some(at);
                break;
            }
        }
        match found {
            Some(at) => groups[at].1.push(row),
            None => groups.push((key.clone(), vec![row])),
        }
    }
    Ok(groups)
}

/// Spells the fields above the last of a table's `groups`, in the order of their fields, as the first of them with that
/// value does, though they stand beside each other and not in one another: both `East` for `east Pen` and `East Pad`
/// below it, and `East`, `East` and `East` for `East a`, `East b` and `east c`. A sort shows it, but does not change it
/// (Excel 16.0.20527, sheet dch9u_functions of the function captures; 16.0.20729, docs/reviews/smart-fuzzer/table-labels.md). The last
/// field keeps its own row's spelling, as in [`spell_as_first`] (engine case ms-groupedit-table).
fn spell_table_labels(site: &Site<'_>, groups: &mut [Group]) -> Step<()> {
    for level in 0..groups.first().map_or(0, |group| group.0.len().saturating_sub(1)) {
        let mut spelled: Vec<CalcValue> = Vec::new();
        for (fields, ..) in &mut *groups {
            let mut first = None;
            for value in &spelled {
                if same(site, value, &fields[level])? {
                    first = Some(value.clone());
                    break;
                }
            }
            match first {
                Some(value) => fields[level] = value,
                None => spelled.push(fields[level].clone()),
            }
        }
    }
    Ok(())
}

/// Spells the fields above the last of `groups`, in the order of their fields, as the first group under them does,
/// wherever a sort by value shows it. A group's last field is spelled as in its own first row, so `x` under one parent
/// and `X` under another both stay (Excel 16.0.20729, engine cases ms-groupedit-parent, -child, -sort and -rank).
fn spell_as_first(site: &Site<'_>, groups: &mut [Group]) -> Step<()> {
    for at in 1..groups.len() {
        let (before, from_here) = groups.split_at_mut(at);
        let (above, fields) = (&before[at - 1].0, &mut from_here[0].0);
        for level in 0..fields.len().saturating_sub(1) {
            if !same(site, &above[level], &fields[level])? {
                break;
            }
            fields[level] = above[level].clone();
        }
    }
    Ok(())
}

/// Replay completed callback values before asking the invoker for the next callback.
struct Calls {
    done: Vec<CalcValue>,
    next: usize,
    stopped: bool,
}

/// Calls `f`, through the services' invoker.
fn call(
    site: &Site<'_>,
    sv: &mut EvalServices<'_>,
    calls: &mut Calls,
    f: &CalcValue,
    args: &[CalcValue],
) -> Step<CalcValue> {
    if let Some(value) = calls.done.get(calls.next) {
        calls.next += 1;
        return Ok(value.clone());
    }
    // A LAMBDA runs in a clear floating-point status; a function given by its name meets the
    // status as its own call does ([`crate::float_status::calling_lambda`]).
    if is_lambda(f) {
        crate::float_status::calling_lambda(sv);
    }
    let Some(invoker) = sv.callables() else {
        return Err(site.not_modelled(None));
    };
    // A reference the function gives stays one: the group's cell holds it
    // ([`CalcValue::group_cell_reference`]).
    match invoker.call_slice_keeping_reference(f, args) {
        Ok(Some(value)) => {
            calls.done.push(value.clone());
            calls.next += 1;
            Ok(value)
        }
        Ok(None) => {
            calls.stopped = true;
            // The pass ends here; the marker is never a result (see `GroupingTask`).
            Err(Exit::Error(W::Calc))
        }
        Err(CallAbandoned) => Err(site.not_modelled(None)),
    }
}

/// GROUPBY or PIVOTBY as a kernel that retains its progress across a wait or a yield: the calls of
/// its function made so far, and the arguments. A pass that stops at a call still in progress
/// runs again from its start when the kernel is advanced, which repeats only pure work.
#[derive(Debug)]
struct GroupingTask {
    id: FunctionId,
    pivot: bool,
    arguments: Vec<CalcValue>,
    done: Vec<CalcValue>,
}

impl KernelTask for GroupingTask {
    fn advance(
        &mut self,
        _elements: usize,
        sv: &mut EvalServices<'_>,
    ) -> Result<Option<CalcValue>, FunctionFault> {
        let site = Site::new(self.id, sv);
        let mut calls = Calls {
            done: std::mem::take(&mut self.done),
            next: 0,
            stopped: false,
        };
        let outcome = if self.pivot {
            pivotby(&site, &self.arguments, sv, &mut calls)
        } else {
            groupby(&site, &self.arguments, sv, &mut calls)
        };
        let Calls { done, stopped, .. } = calls;
        self.done = done;
        match outcome {
            Err(Exit::Error(_)) if stopped => Ok(None),
            Ok(value) => Ok(Some(value)),
            Err(Exit::Error(code)) => Ok(Some(CalcValue::error(code))),
            Err(Exit::Fault(fault)) => Err(fault),
        }
    }

    fn completed_elements(&self) -> usize {
        self.done.len()
    }
}

fn grouping_task(site: &Site<'_>, a: &[CalcValue], pivot: bool) -> Step<Box<dyn KernelTask>> {
    Ok(Box::new(GroupingTask {
        id: site.id(),
        pivot,
        arguments: a.to_vec(),
        done: Vec::new(),
    }))
}

fn groupby_task(
    site: &Site<'_>,
    a: &[CalcValue],
    _: &mut EvalServices<'_>,
) -> Step<Box<dyn KernelTask>> {
    grouping_task(site, a, false)
}

fn pivotby_task(
    site: &Site<'_>,
    a: &[CalcValue],
    _: &mut EvalServices<'_>,
) -> Step<Box<dyn KernelTask>> {
    grouping_task(site, a, true)
}

fn column(values: Vec<CalcValue>) -> CalcValue {
    let rows = values.len().max(1);
    let cells = if values.is_empty() {
        vec![CalcValue::empty()]
    } else {
        values
    };
    CalcValue::array(
        CalcArray::new(ArrayShape { rows, cols: 1 }, cells).expect("a column of its own length"),
    )
}

/// One aggregate: `f` called with the values of `column_index` of `rows`, and, when `f` takes two
/// arguments, those of `relative`; an array result is kept as the cell's value, and so is a
/// reference result ([`CalcValue::group_cell_reference`]).
#[allow(clippy::too_many_arguments)]
fn aggregate(
    site: &Site<'_>,
    sv: &mut EvalServices<'_>,
    calls: &mut Calls,
    f: &CalcValue,
    values: &Table,
    column_index: usize,
    rows: &[usize],
    relative: &[usize],
) -> Step<CalcValue> {
    let pick = |rows: &[usize]| -> Vec<CalcValue> {
        rows.iter()
            .map(|&r| match values.rows[r][column_index].core_ref() {
                CoreRef::Missing => CalcValue::empty(),
                _ => values.rows[r][column_index].clone(),
            })
            .collect()
    };
    let two = f.callable_value().is_some_and(|c| c.arity().min >= 2);
    let mut args = vec![column(pick(rows))];
    if two {
        args.push(column(pick(relative)));
    }
    let result = call(site, sv, calls, f, &args)?;
    if result.callable_value().is_some() {
        return Ok(CalcValue::error(W::Calc));
    }
    Ok(match result.core_ref() {
        CoreRef::Array(array) => CalcValue::array(array.clone().ordinary()),
        CoreRef::Reference(reference) => CalcValue::group_cell_reference(reference.clone()),
        CoreRef::Missing => CalcValue::empty(),
        _ => result,
    })
}

fn text(s: &str) -> CalcValue {
    CalcValue::text(ExcelText::from_interop_assignment(s))
}

/// What the header argument says: whether the tables hold a header row, and whether the result
/// shows headers. Omitted, the values' first column decides. Text over a value that is not text
/// (or over nothing) is a header row; a column all of text is data; text over text with a value
/// that is not text below is #VALUE!, and a first value that is not text is data (Excel
/// 16.0.20625, fx-fn-d2z-1 and -2, COUNTA by A1:A4: v, TRUE, 1, 2 and v, 1, 2, 4, v over a blank or
/// an error have a header; 7, 1, 2, 4 and #DIV/0!, 1, 2, 4 none; h, t, 3, 5 and v, "", 2, 4 #VALUE!,
/// also as the first of two columns; v over w data, as v1, x, y, z (S13); v alone a header with no
/// data, #VALUE!; `HSTACK(G1:G4,B1:B4)` (7 above v) none, `HSTACK(B1:B4,H1:H4)` a header).
fn headers(number: Option<f64>, values: &Table) -> Step<(bool, bool)> {
    match whole(number)? {
        None => {
            let is_text = |cells: &Vec<CalcValue>| cells.first().is_some_and(|cell| cell.as_text().is_some());
            let mut rows = values.rows.iter();
            if !rows.next().is_some_and(is_text) {
                return Ok((false, false));
            }
            if !rows.next().is_some_and(is_text) {
                return Ok((true, false));
            }
            if rows.all(is_text) {
                Ok((false, false))
            } else {
                fail(W::Value)
            }
        }
        Some(0) => Ok((false, false)),
        Some(1) => Ok((true, false)),
        Some(2) => Ok((false, true)),
        Some(3) => Ok((true, true)),
        Some(_) => fail(W::Value),
    }
}

/// The (value column, function) pairs the aggregates take.
fn pairs(functions: &[CalcValue], value_cols: usize) -> Step<Vec<(usize, usize)>> {
    if functions.len() == 1 || value_cols == 0 {
        // One function takes each value column; with no values there is nothing to take.
        Ok((0..value_cols).map(|v| (v, 0)).collect())
    } else if value_cols == 1 {
        Ok((0..functions.len()).map(|f| (0, f)).collect())
    } else if value_cols == functions.len() {
        Ok((0..value_cols).map(|i| (i, i)).collect())
    } else {
        fail(W::Value)
    }
}

/// A function's name as a header shows it.
fn function_name(f: &CalcValue) -> CalcValue {
    text(f.callable_value().map(|c| c.summary()).unwrap_or(""))
}

/// A group: its fields, the rows that share them, and (GROUPBY) its aggregates, one per pair.
type Group = (Vec<CalcValue>, Vec<usize>, Vec<CalcValue>);

/// A key the groups sort by.
#[derive(Clone, Copy)]
enum Key {
    /// A row (or column) field, by its place.
    Field(usize),
    /// The value a sort by a value column compares at a level of the hierarchy: the total of the
    /// groups sharing the first `level + 1` fields.
    Total(usize),
    /// The group's own value in the value column.
    Own,
    /// The group's place among those that share every field but the last.
    Place,
}

/// The groups sorted: each row field ascending unless `entries` turn it, with the hierarchy kept
/// (`tabular` false) or in the entries' order (`tabular` true). An entry past the fields sorts by
/// that value column: in a table by the group's own value; in the hierarchy, each level's groups
/// by their totals at that level (the groups sharing the first field by their total over that
/// field, then within each, the groups sharing the first two by theirs, and so on), a field
/// breaking a tie (Excel 16.0, sweep280 cfr2
/// fx-fn-uc5-3, Region and City by Cat and Sub, PERCENTOF: `=PIVOTBY(E1:F7,G1:H7,I1:I7,PERCENTOF,
/// 3,2,-3,2,,,4)` puts West (0.714) before East (0.286), LA (0.6) before SF (0.4), and Boston
/// before NY, 0.5 each; sorting the columns by -3 puts B before A, and Y before Z). `levels` holds,
/// for each group, its totals at the levels the sort reads, the last its own value; empty when no
/// value column is named. Only the first `ranked` levels above the groups rank by their totals;
/// a level past them keeps its field's order, the groups themselves always ranking by their own.
fn sort_groups(
    site: &Site<'_>,
    groups: &mut [Group],
    fields: usize,
    entries: &[i64],
    tabular: bool,
    levels: &[Vec<CalcValue>],
    ranked: usize,
) -> Step<()> {
    // (key, descending), in priority order.
    let mut keys: Vec<(Key, bool)> = Vec::new();
    let direction = |column: usize| {
        entries
            .iter()
            .find(|e| e.unsigned_abs() as usize == column + 1)
            .is_some_and(|e| *e < 0)
    };
    let by_value = entries.iter().find(|e| e.unsigned_abs() as usize > fields).map(|e| *e < 0);
    if tabular {
        for e in entries {
            let column = (e.unsigned_abs() - 1) as usize;
            let key = if column < fields { Key::Field(column) } else { Key::Own };
            keys.push((key, *e < 0));
            if column >= fields && fields > 1 {
                keys.push((Key::Place, false));
            }
        }
        for c in 0..fields {
            if !keys.iter().any(|(k, _)| matches!(k, Key::Field(f) if *f == c)) {
                keys.push((Key::Field(c), false));
            }
        }
    } else {
        for c in 0..fields {
            if let Some(descending) = by_value.filter(|_| c < ranked || c + 1 == fields) {
                keys.push((Key::Total(c), descending));
            }
            keys.push((Key::Field(c), direction(c)));
        }
    }
    // Groups of a table whose amounts tie: first the first group of every parent, then the second of every parent that
    // has one, each round in the fields' order (docs/reviews/smart-fuzzer/group-tied-amounts.md, Excel 16.0.20729, 62
    // formulas: East has Pad and Pen and West only Pen, so West's Pen comes before East's).
    let mut places = vec![0; groups.len()];
    if keys.iter().any(|(key, _)| matches!(key, Key::Place)) {
        let mut in_order: Vec<usize> = (0..groups.len()).collect();
        let by_fields: Vec<(Key, bool)> = (0..fields).map(|field| (Key::Field(field), false)).collect();
        sort_by_keys(site, groups, &mut in_order, &by_fields, tabular, levels, &places)?;
        for pair in in_order.windows(2) {
            let (before, group) = (&groups[pair[0]].0, &groups[pair[1]].0);
            let mut same = true;
            for field in 0..fields - 1 {
                same = same && matches!(order(site, &before[field], &group[field]), Ok(Ordering::Equal));
            }
            places[pair[1]] = if same { places[pair[0]] + 1 } else { 0 };
        }
    }
    let mut sorted: Vec<usize> = (0..groups.len()).collect();
    sort_by_keys(site, groups, &mut sorted, &keys, tabular, levels, &places)?;
    let order: Vec<_> = sorted.iter().map(|&at| groups[at].clone()).collect();
    groups.clone_from_slice(&order);
    Ok(())
}

/// Sorts `sorted`, indexes of `groups`, by `keys` as [`sort_groups`] builds them.
fn sort_by_keys(
    site: &Site<'_>,
    groups: &[Group],
    sorted: &mut [usize],
    keys: &[(Key, bool)],
    tabular: bool,
    levels: &[Vec<CalcValue>],
    places: &[usize],
) -> Step<()> {
    let mut refused: Option<Exit> = None;
    sorted.sort_by(|&x, &y| {
        if refused.is_some() {
            return Ordering::Equal;
        }
        for &(key, descending) in keys {
            let (u, v) = match key {
                Key::Field(column) => (&groups[x].0[column], &groups[y].0[column]),
                Key::Total(level) => (&levels[x][level], &levels[y][level]),
                Key::Own => (levels[x].last().expect("a value"), levels[y].last().expect("a value")),
                Key::Place => match places[x].cmp(&places[y]) {
                    Ordering::Equal => continue,
                    order => return order,
                },
            };
            // A blank key comes last in either direction, as SORT places it (lookup r12 A13:
            // `=GROUPBY(A2:A6,C2:C6,SUM,0,0,-1)` gives q, p, the empty text, then the blank). In a table it counts as
            // after the others and turns with the sort (docs/reviews/smart-fuzzer/group-blank-first.md, Excel 16.0.20729).
            let blank = |value: &CalcValue| kind(value) == BLANK;
            match (blank(u), blank(v)) {
                (true, false) => return if tabular && descending { Ordering::Less } else { Ordering::Greater },
                (false, true) => return if tabular && descending { Ordering::Greater } else { Ordering::Less },
                _ => {}
            }
            match order(site, u, v) {
                Ok(Ordering::Equal) => continue,
                Ok(o) => return if descending { o.reverse() } else { o },
                Err(exit) => {
                    refused = Some(exit);
                    return Ordering::Equal;
                }
            }
        }
        Ordering::Equal
    });
    refused.map_or(Ok(()), Err)
}

/// The value column `entries` sort by, as an index into the `pairs` pairs, if any.
fn value_sort(entries: &[i64], fields: usize, pairs: usize) -> Option<usize> {
    entries
        .iter()
        .map(|e| e.unsigned_abs() as usize)
        .find(|&column| column > fields)
        .map(|column| column - fields - 1)
        .filter(|&pair| pair < pairs)
}

/// For a sort by a value column: each group's totals at the levels from the first to `through`,
/// `total` of k, the rows of the groups sharing its first k fields and their parent's (the groups
/// sharing the first k - 1) for k from 1.
fn level_totals(
    site: &Site<'_>,
    groups: &[Group],
    through: usize,
    all: &[usize],
    mut total: impl FnMut(usize, &[usize], &[usize]) -> Step<CalcValue>,
) -> Step<Vec<Vec<CalcValue>>> {
    let mut out = Vec::with_capacity(groups.len());
    for g in groups {
        let mut levels = Vec::with_capacity(through);
        for k in 1..=through {
            let members = parent(site, groups, &g.0, k + 1, all)?;
            let up = parent(site, groups, &g.0, k, all)?;
            levels.push(total(k, &members, &up)?);
        }
        out.push(levels);
    }
    Ok(out)
}

/// The table as an array, one cell too (Excel 16.0.20625, 2026-12-22, text1-one-cell-arrays:
/// `=TYPE(PIVOTBY(,,{1;2},SUM))` is 64 and `=EXPAND({5},2,2,PIVOTBY(,,{1;2},SUM))` #VALUE!).
fn result(rows: Vec<Vec<CalcValue>>) -> Step<CalcValue> {
    Ok(CalcValue::array(
        CalcArray::from_rows(rows).ok_or(Exit::Error(W::Value))?,
    ))
}

/// The values of argument `index` for fields of `height` rows: left out, a table of no columns, so
/// that no function is called and no header is guessed (Excel 16.0.20625, eval1 q4:
/// `=GROUPBY({2;1;2},,SUM)` is 1, 2, Total, `=GROUPBY({"k";"p";"q"},,SUM,,0)` k, p, q and
/// `=GROUPBY({1;2},,HSTACK(SUM,MAX),0,0)` 1, 2; `=PIVOTBY({1;2},{3;4},,SUM,0,0,,0)` shows the fields
/// around blank cells).
fn values_table(site: &Site<'_>, a: &[CalcValue], index: usize, height: usize, sv: &mut EvalServices<'_>) -> Step<Table> {
    if a[index].is_missing() {
        return Ok(Table { rows: vec![Vec::new(); height], cols: 0, referenced: false });
    }
    table(site, a, index, sv)
}

fn groupby(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    calls: &mut Calls,
) -> Step<CalcValue> {
    use Role::{Fields, Other, Values, Whole};
    let numbers = take(site, a, &[Fields, Values, Other, Whole, Whole, Other, Other, Whole], sv)?;
    let fields = table(site, a, 0, sv)?;
    let values = values_table(site, a, 1, fields.height(), sv)?;
    let functions = functions_for(&values, a, 2)?;
    let down = functions.down;
    if fields.height() != values.height() {
        return fail(W::Value);
    }
    let (has_header, show) = headers(numbers[3], &values)?;
    let depth = whole(numbers[4])?.unwrap_or(1);
    let entries = sort_entries(site, a, 5, sv)?;
    let tabular = match whole(numbers[7])? {
        None | Some(0) => false,
        Some(1) => true,
        Some(_) => return fail(W::Value),
    };
    let start = usize::from(has_header);
    if values.height() <= start {
        return fail(W::Value);
    }
    fields.fields_from(start)?;
    let count = values.height() - start;
    let keep = filter(site, a, 6, count, values.height(), !has_header && fields.cols <= 1 && values.cols <= 1, sv)?;
    let k = fields.cols;
    // A subtotal level for each row field below the depth, as PIVOTBY's (lookup r12 A13 and B-grp:
    // with three fields depth 3 and -3 subtotal the first two fields, 4 is #VALUE!, and with two 3).
    if depth.unsigned_abs() > 1 && (depth.unsigned_abs() as usize > k || tabular) {
        return fail(W::Value);
    }
    let pairs = pairs(&functions.list, values.cols)?;
    // Laid down, the functions share one value column.
    let pair_names: Vec<CalcValue> = pairs.iter().map(|&(_, f)| functions.names[f].clone()).collect();
    let entries = named_columns(entries, k, if down { 1 } else { pairs.len() })?;
    let rows: Vec<usize> = (start..values.height())
        .filter(|r| keep[r - start])
        .collect();
    // The grand total is worked first, then the groups as they are shown, then the subtotals: under
    // a raised floating-point status the first call of a checked function is the one that is #NUM!
    // (Excel 16.0.20625, cfr2 fx-fn-d2z-8: `=IF(J1,1,2)*0+CHOOSECOLS(GROUPBY(E2:E7,I2:I7,SUM),2)` over
    // East 10, 20, 30 and West 40, 50, 60 is 60;150;#NUM!, the total on top at depth -1, with two
    // fields at depth 2 or -2 the grand total alone, and with no total #NUM!;150; eval1 q4, a 10, b
    // 40, c 30, d 20: `..,SUM,0,0,-1)` is #NUM!;30;40;10). A sort by a value works the grand total
    // first whether it is shown or not: `..,SUM,0,0,2)` is 10;20;30;40 and `..,SUM,0,0,-2)`
    // 40;30;20;10.
    let by_value = value_sort(&entries, k, pairs.len());
    let mut grand = Vec::new();
    if k > 0 {
        // Not shown, it is worked for the sorted values alone (cfr2 flag-392: with
        // `HSTACK(GEOMEAN,SUM),0,0,-2)`, sorted by GEOMEAN, the first group's SUM is the #NUM!).
        let worked = if depth != 0 { &pairs[..] } else { by_value.map_or(&[][..], |p| &pairs[p..=p]) };
        for &(v, f) in worked {
            grand.push(aggregate(site, sv, calls, &functions.list[f], &values, v, &rows, &rows)?);
        }
    }
    let mut groups: Vec<Group> =
        group(site, &fields.rows, &rows)?.into_iter().map(|(key, members)| (key, members, Vec::new())).collect();
    // A table's groups are worked in the ascending order of their fields, whatever order they are
    // shown in (eval1 q5: `..,SUM,0,0,-1,,1)` is 20;30;40;#NUM!, a's sum the first).
    let shown_as_worked = by_value.is_none() && !tabular;
    sort_groups(site, &mut groups, k, if shown_as_worked { &entries } else { &[] }, false, &[], k)?;
    if tabular {
        spell_table_labels(site, &mut groups)?;
    } else {
        spell_as_first(site, &mut groups)?;
    }
    for (_, members, aggregates) in &mut groups {
        for &(v, f) in &pairs {
            aggregates.push(aggregate(site, sv, calls, &functions.list[f], &values, v, members, &rows)?);
        }
    }
    // A sort by a value column reads each level's totals in the hierarchy, its own values in a table.
    if let Some(p) = by_value {
        let (v, f) = pairs[p];
        let through = if tabular { 0 } else { k - 1 };
        let mut levels = level_totals(site, &groups, through, &rows, |_, members, _| {
            aggregate(site, sv, calls, &functions.list[f], &values, v, members, &rows)
        })?;
        for (levels, g) in levels.iter_mut().zip(&groups) {
            levels.push(g.2[p].clone());
        }
        sort_groups(site, &mut groups, k, &entries, tabular, &levels, k)?;
    } else if tabular {
        sort_groups(site, &mut groups, k, &entries, true, &[], k)?;
    }
    let mut out: Vec<Vec<CalcValue>> = Vec::new();
    if (functions.list.len() > 1 || functions.labelled) && !down {
        let mut header = vec![text(""); k];
        header.extend(pair_names.iter().cloned());
        out.push(header);
    }
    if show {
        let mut header: Vec<CalcValue> = (0..k)
            .map(|c| {
                if has_header {
                    fields.rows[0][c].clone()
                } else {
                    text(&format!("Row Field {}", c + 1))
                }
            })
            .collect();
        // Laid down over several value columns, a column names them, not this row.
        let named_down = down && values.cols > 1;
        for &(v, _) in &pairs {
            header.push(if named_down {
                text("")
            } else if has_header {
                values.rows[0][v].clone()
            } else {
                text(&format!("Value {}", v + 1))
            });
        }
        out.push(header);
    }
    for line in lines(site, &groups, k, depth, &rows)? {
        let mut row = line.labels;
        match line.group {
            Some(g) => row.extend(groups[g].2.iter().cloned()),
            None if line.grand => row.extend(grand.iter().cloned()),
            None => {
                for &(v, f) in &pairs {
                    row.push(aggregate(site, sv, calls, &functions.list[f], &values, v, &line.members, &rows)?);
                }
            }
        }
        out.push(row);
    }
    if down {
        // Over several value columns, a result that shows headers names each row's value column
        // beside its function (Excel 16.0.20625, sweep280 lookup r12 A13 and C-grp:
        // `=GROUPBY(A1:A4,B1:C4,VSTACK(SUM,MAX),3,0)` is k|||, p|SUM|v1|0, p|MAX|v2|30, ..., with
        // field_headers 2 "Value 1" and "Value 2", with 0 or 1 no such column).
        let columns: Vec<CalcValue> = pairs
            .iter()
            .map(|&(v, _)| if has_header { values.rows[0][v].clone() } else { text(&format!("Value {}", v + 1)) })
            .collect();
        let named = (show && values.cols > 1).then_some(columns.as_slice());
        out = laid_down(out, usize::from(show), k, pairs.len(), &pair_names, named);
    }
    for row in &mut out {
        for cell in row.iter_mut() {
            if matches!(cell.core_ref(), CoreRef::Missing) {
                *cell = text("");
            }
        }
    }
    result(out)
}

/// A total of a PIVOTBY result: its place, a line of the row axis or of the column axis naming the
/// first `named` fields of the group whose first row is `first`, in the other axis' total.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    across: bool,
    named: usize,
    first: usize,
}

impl Place {
    /// The grand total, of both axes.
    const ROOT: Self = Self { across: false, named: 0, first: 0 };

    fn of(across: bool, named: usize, members: &[usize]) -> Self {
        match named {
            0 => Self::ROOT,
            _ => Self { across, named, first: members.iter().copied().min().unwrap_or(0) },
        }
    }
}

/// The totals a sort by a value worked out, each shown as it was then: a total is worked out once
/// (Excel 16.0.20625, eval1 q4, columns a 10, b 40, c 30, d 20 under a raised floating-point
/// status: `=PIVOTBY(H1:H4,G1:G4,I1:I4,SUM,0,1,,0,-2)` puts a, whose total is #NUM!, first, and
/// shows it).
#[derive(Default)]
struct Totals(Vec<(Place, usize, CalcValue)>);

impl Totals {
    /// The total of `pair` at `place`, worked out by `work` unless it was before.
    fn at(&mut self, place: Place, pair: usize, work: impl FnOnce() -> Step<CalcValue>) -> Step<CalcValue> {
        if let Some((.., value)) = self.0.iter().find(|(at, of, _)| *at == place && *of == pair) {
            return Ok(value.clone());
        }
        let value = work()?;
        self.0.push((place, pair, value.clone()));
        Ok(value)
    }
}

/// One row or column of a PIVOTBY result along an axis: its labels (one per field), the rows it
/// aggregates, and whether it is the grand total.
struct Line {
    labels: Vec<CalcValue>,
    members: Vec<usize>,
    /// How many fields the line names: all for a group, k for a subtotal of the first k, none
    /// for the grand total.
    named: usize,
    grand: bool,
    /// A subtotal of a run of groups (not the grand total).
    subtotal: bool,
    /// The group a line of one group shows, by its place in the sorted groups.
    group: Option<usize>,
}

/// The lines of an axis whose sorted `groups` have `fields` fields, at total depth `depth`: the
/// groups, a subtotal after (before, for a negative depth) each run of groups sharing their first
/// k fields for each k below the depth, and the grand total over `all`.
fn lines(
    site: &Site<'_>,
    groups: &[Group],
    fields: usize,
    depth: i64,
    all: &[usize],
) -> Step<Vec<Line>> {
    // An axis of no fields is its one group; its total would be that group again, and is not shown.
    let depth = if fields == 0 { 0 } else { depth };
    let levels = depth.unsigned_abs() as usize;
    let before = depth < 0;
    let mut labels = vec![text(""); fields.max(1)];
    labels[0] = text(if levels >= 2 { "Grand Total" } else { "Total" });
    let grand = Line {
        labels,
        members: all.to_vec(),
        named: 0,
        grand: true,
        subtotal: false,
        group: None,
    };
    let mut out = Vec::new();
    subtotalled(site, groups, 0, 0, levels, before, fields, &mut out)?;
    match depth {
        d if d > 0 => out.push(grand),
        d if d < 0 => out.insert(0, grand),
        _ => {}
    }
    Ok(out)
}

/// The order the lines of an axis are worked in: the grand total first, then the others as they are
/// shown. Under a raised floating-point status the first call of a checked function is the one
/// that is #NUM! (Excel 16.0.20625, cfr2 fx-fn-d2z-8, East and West by A and B:
/// `=IF(J1,1,2)*0+DROP(PIVOTBY(E2:E7,G2:G7,I2:I7,SUM),1,1)` is #NUM! in the grand total alone; with
/// only the total row (`..,SUM,0,1,,0)`) in its A cell, with only the total column (`..,0,0,,1)`) in
/// East's total, with no totals in East's A cell).
fn worked_order(lines: &[Line]) -> impl Iterator<Item = usize> + '_ {
    let grand = lines.iter().position(|line| line.grand);
    grand.into_iter().chain((0..lines.len()).filter(move |&at| Some(at) != grand))
}

/// The rows of the parent of a line naming the first `named` of `labels`: the groups sharing all
/// but the last of those fields. A grand total (naming none) is its own parent, `all`.
fn parent(
    site: &Site<'_>,
    groups: &[Group],
    labels: &[CalcValue],
    named: usize,
    all: &[usize],
) -> Step<Vec<usize>> {
    let Some(shared) = named.checked_sub(1) else {
        return Ok(all.to_vec());
    };
    let mut rows = Vec::new();
    'groups: for g in groups {
        for (key, label) in g.0.iter().zip(&labels[..shared]) {
            if !same(site, key, label)? {
                continue 'groups;
            }
        }
        rows.extend_from_slice(&g.1);
    }
    // In the order of the data, not of the groups (Excel 16.0.20729, engine case ms-groupedit-trace).
    rows.sort_unstable();
    Ok(rows)
}

/// The lines of `groups`, which share their first `level` fields, with a subtotal for each run of
/// them sharing field `level` while `level + 1` is below `levels`.
#[allow(clippy::too_many_arguments)]
fn subtotalled(
    site: &Site<'_>,
    groups: &[Group],
    offset: usize,
    level: usize,
    levels: usize,
    before: bool,
    fields: usize,
    out: &mut Vec<Line>,
) -> Step<()> {
    if level + 1 >= levels {
        for (at, g) in groups.iter().enumerate() {
            out.push(Line {
                labels: g.0.clone(),
                members: g.1.clone(),
                named: fields,
                grand: false,
                subtotal: false,
                group: Some(offset + at),
            });
        }
        return Ok(());
    }
    let mut at = 0;
    while at < groups.len() {
        let mut end = at + 1;
        while end < groups.len() && same(site, &groups[end].0[level], &groups[at].0[level])? {
            end += 1;
        }
        let run = &groups[at..end];
        let mut labels = vec![text(""); fields];
        labels[..=level].clone_from_slice(&run[0].0[..=level]);
        // A subtotal takes its rows in the order of the data, as the grand total does.
        let mut members: Vec<usize> = run.iter().flat_map(|g| g.1.iter().copied()).collect();
        members.sort_unstable();
        let subtotal = Line {
            labels,
            members,
            named: level + 1,
            grand: false,
            subtotal: true,
            group: None,
        };
        if before {
            out.push(subtotal);
            subtotalled(site, run, offset + at, level + 1, levels, before, fields, out)?;
        } else {
            subtotalled(site, run, offset + at, level + 1, levels, before, fields, out)?;
            out.push(subtotal);
        }
        at = end;
    }
    Ok(())
}

fn pivotby(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    calls: &mut Calls,
) -> Step<CalcValue> {
    // Row or column fields left out are an axis of no fields: its one group holds every row
    // (Excel 16.0, sweep280 cfr2 B14-arrays: `=PIVOTBY(,C1:C4,D1:D4,SUM)` is A|B|Total over
    // 15|55|70, `=PIVOTBY(B1:B4,,D1:D4,SUM)` East|40, West|30, Total|70).
    use Role::{Fields, Other, Values, Whole};
    let numbers = take(
        site,
        a,
        &[Fields, Fields, Values, Other, Whole, Whole, Other, Whole, Other, Other, Whole],
        sv,
    )?;
    let axis = |index: usize, sv: &mut EvalServices<'_>| -> Step<Option<Table>> {
        if a[index].is_missing() {
            return Ok(None);
        }
        table(site, a, index, sv).map(Some)
    };
    let row_fields = axis(0, sv)?;
    let col_fields = axis(1, sv)?;
    let Some(height) = [&row_fields, &col_fields].iter().find_map(|axis| axis.as_ref().map(Table::height)).or_else(|| {
        // Neither axis given: every row of the values is one group.
        (!a[2].is_missing()).then_some(0)
    }) else {
        // Nothing given at all is no table (Excel 16.0.20625, eval1 q4: `=PIVOTBY(,,,SUM,0)`).
        return fail(W::Value);
    };
    let values = values_table(site, a, 2, height, sv)?;
    let no_fields = || Table { rows: vec![Vec::new(); values.height()], cols: 0, referenced: false };
    let row_fields = row_fields.unwrap_or_else(no_fields);
    let col_fields = col_fields.unwrap_or_else(no_fields);
    let functions = functions_for(&values, a, 3)?;
    let down = functions.down;
    if row_fields.height() != values.height() || col_fields.height() != values.height() {
        return fail(W::Value);
    }
    let (has_header, show) = headers(numbers[4], &values)?;
    let row_depth = whole(numbers[5])?.unwrap_or(1);
    let row_entries = sort_entries(site, a, 6, sv)?;
    let col_depth = whole(numbers[7])?.unwrap_or(1);
    let col_entries = sort_entries(site, a, 8, sv)?;
    if show && values.cols == 0 && col_fields.cols > 0 {
        // Excel gives no answer: it stays busy until it is stopped (16.0.20625, eval1 q5:
        // `=PIVOTBY({1;2},{3;4},,SUM,2)`, `..,SUM,3)` and `=PIVOTBY(,{1;2},,SUM,3)`).
        return Err(site.not_modelled(Some(4)));
    }
    let relative_to = whole(numbers[10])?.unwrap_or(0);
    let pairs = pairs(&functions.list, values.cols)?;
    let start = usize::from(has_header);
    if values.height() <= start {
        return fail(W::Value);
    }
    row_fields.fields_from(start)?;
    col_fields.fields_from(start)?;
    let count = values.height() - start;
    let narrow = [&row_fields, &col_fields, &values].iter().all(|table| table.cols <= 1);
    let keep = filter(site, a, 9, count, values.height(), !has_header && narrow, sv)?;
    // An axis left out takes no total depth and no sort order: either given is #VALUE! (Excel 16.0,
    // sweep280 cfr2 fx-fn-uc5-4: `=PIVOTBY(,G2:G7,I2:I7,SUM,,0)`, `..,SUM,,-1)` and `..,SUM,,1,1)`
    // are #VALUE!, as are `=PIVOTBY(E2:E7,,I2:I7,SUM,,,,0)` and `..,,,,-1)`).
    for (axis, depth, sort) in [(0, 5, 6), (1, 7, 8)] {
        if a[axis].is_missing() && (given(a, depth) || given(a, sort)) {
            return fail(W::Value);
        }
    }
    let (kr, kc) = (row_fields.cols, col_fields.cols);
    for (depth, fields) in [(row_depth, kr), (col_depth, kc)] {
        if depth.unsigned_abs() > 1 && depth.unsigned_abs() as usize > fields {
            return fail(W::Value);
        }
    }
    if !(0..=4).contains(&relative_to) {
        return fail(W::Value);
    }
    let rows: Vec<usize> = (start..values.height())
        .filter(|r| keep[r - start])
        .collect();
    let mut row_groups: Vec<Group> =
        group(site, &row_fields.rows, &rows)?
            .into_iter()
            .map(|(k, m)| (k, m, Vec::new()))
            .collect();
    let mut col_groups: Vec<Group> =
        group(site, &col_fields.rows, &rows)?
            .into_iter()
            .map(|(k, m)| (k, m, Vec::new()))
            .collect();
    let np = pairs.len();
    // The rows each cell of the result aggregates, and the rows its two-argument function is
    // relative to.
    let intersect = |x: &[usize], y: &[usize]| -> Vec<usize> {
        x.iter().copied().filter(|r| y.contains(r)).collect()
    };
    // Each line comes with its rows and its parent's rows: 0 the column total (the column's rows),
    // 1 the row total, 2 the grand total, 3 the parent column total (the row's rows in the
    // column's parent), 4 the parent row total (the column's rows in the row's parent) (Excel
    // 16.0, sweep280 B10-aggregate, two row and two column fields at depth 2:
    // `=PIVOTBY(E1:F7,G1:H7,I1:I7,PERCENTOF,3,2,,2,,,3)` gives East NY under A X 10/10, against
    // the column A, under A's subtotal 10/30, against the Grand Total column, and 1 under the
    // Grand Total; with 4, East NY under A X is 10/40, against East, and East 40/80, against the
    // Grand Total row).
    let relative = |(row_members, row_parent): (&[usize], &[usize]),
                    (col_members, col_parent): (&[usize], &[usize])|
     -> Vec<usize> {
        match relative_to {
            0 => col_members.to_vec(),
            1 => row_members.to_vec(),
            2 => rows.clone(),
            3 => intersect(row_members, col_parent),
            _ => intersect(col_members, row_parent),
        }
    };
    // Only 3 and 4 read a parent; the others are given none, so as not to gather every group's
    // parent rows.
    let parents = relative_to >= 3;
    // A value column a sort order names sorts the groups by their totals, the values of the
    // Total column (row groups) or the Total row (column groups), at each level of the hierarchy
    // (Excel 16.0.20625, sweep280 whole/w5-sort: `=PIVOTBY(B1:B4,C1:C4,A1:A4,SUM,0,1,-2)` puts c (9)
    // before a and b (5 each, kept in order), `=PIVOTBY(...,1,1,-2)` the columns x (10) before y
    // (9); `sort_groups` for several fields). The column fields' names sit above the column of the
    // group first in the fields' order, wherever a sort by value puts it (Excel 16.0, sweep280 cfr2
    // fx-fn-uc5-3: `=PIVOTBY(E1:F7,G1:H7,I1:I7,PERCENTOF,3,2,,2,-3,,3)` orders the columns B Y, B Z,
    // B, A X, A, Grand Total and names "Cat, Sub" above A X; at column depth -2 above A X, after
    // Grand Total and A). The rows rank every level by its total, shown or not; the columns rank
    // only what the Total row shows, each column and the subtotal columns the column depth shows,
    // and a level with no subtotal column keeps its fields' order (fx-fn-uc5-4, Region by Cat and
    // Sub at depth 1: `=PIVOTBY(G2:H7,E2:E7,I2:I7,SUM,0,1,-3)` gives the rows C Y 70, C Z 5, B X
    // 50, A X 30, while `=PIVOTBY(E2:E7,G2:H7,I2:I7,SUM,0,1,,1,-3)` gives the columns A X, B X,
    // C Y, C Z, and with 3 A X, B X, C Z, C Y).
    let mut named_first = None;
    let mut totals = Totals::default();
    let total_column = col_depth != 0 || kc == 0;
    let col_ranked = (col_depth.unsigned_abs() as usize).saturating_sub(1);
    for (groups, entries, fields, across, ranked) in
        [(&mut row_groups, row_entries, kr, true, kr), (&mut col_groups, col_entries, kc, false, col_ranked)]
    {
        // Past its fields a sort order names one of the values a line of the axis shows in its
        // total: a row's lie across the Total column, one per pair when the functions are laid
        // across and one laid down; a column's lie down the Total row, one across and one per
        // pair laid down (Excel 16.0, sweep280 cfr2 fx-fn-uc5-5, two column fields over two value
        // columns: `=PIVOTBY(E2:E7,G2:H7,I2:J7,SUM,0,1,,1,-4)` is #VALUE!, while the rows'
        // `=PIVOTBY(B1:B4,C1:C4,HSTACK(A1:A4,D1:D4),SUM,0,1,-3)` sorts by the second).
        let shown = if across != down { np } else { np.min(1) };
        let entries = &named_columns(entries, fields, shown)?;
        // The rows sort by a value only where the Total column is shown: with column fields and
        // their totals off, the row groups keep their fields' order (Excel 16.0.20625, eval1 q3, a
        // 10, b 22, c 11 over x and y: `=PIVOTBY(G1:G6,H1:H6,I1:I6,SUM,0,0,-2,0)` and `..,2,0)` give
        // a, b, c, `..,-2,1)` b, c, a, `=PIVOTBY(G1:G6,,I1:I6,SUM,0,0,-2)` b, c, a; the columns
        // sort by a value with or without a Total row).
        let named = value_sort(entries, fields, np);
        let by_value = named.filter(|_| !across || total_column);
        let by_fields: &[i64] = if named.is_some() { &[] } else { entries };
        sort_groups(site, groups, fields, by_fields, false, &[], 0)?;
        spell_as_first(site, groups)?;
        if !across {
            named_first = groups.first().map(|g| g.1[0]);
        }
        if let Some(p) = by_value {
            let (v, f) = pairs[p];
            let total = (rows.as_slice(), rows.as_slice());
            let mut work = |named: usize, members: &[usize], up: &[usize]| {
                let line = (members, up);
                totals.at(Place::of(across, named, members), p, || {
                    let rel = if across { relative(line, total) } else { relative(total, line) };
                    aggregate(site, sv, calls, &functions.list[f], &values, v, members, &rel)
                })
            };
            // The grand total is worked first, shown or not, where there is a Total column (Excel
            // 16.0.20625, eval1 q4, under a raised floating-point status, whose first checked call
            // is #NUM!: with no Total row, `..,SUM,0,0,,1,2)` and the rows' `..,SUM,0,0,2,1)` show
            // no #NUM! and sort as without the status, while `..,SUM,0,0,,0,2)` puts a, the first
            // column's total, last).
            if total_column {
                work(0, &rows, &rows)?;
            }
            let levels = level_totals(site, &groups[..], fields, &rows, work)?;
            sort_groups(site, groups, fields, entries, false, &levels, ranked)?;
        }
    }
    let mut out: Vec<Vec<CalcValue>> = Vec::new();
    // Column layout: the column lines, each with np value columns; with the values left out, one blank
    // column for each line of column fields and none without them (Excel 16.0.20625, eval1 q5:
    // `=PIVOTBY({1;2},{3;4},,SUM,0,0,2,1)` is |3|4|Total over 1||| and 2|||,
    // `=PIVOTBY({1;2},,,SUM,0)` 1, 2, Total).
    let width = np.max(usize::from(kc > 0));
    let columns = lines(site, &col_groups, kc, col_depth, &rows)?;
    let mut column_parents = Vec::with_capacity(columns.len());
    for column in &columns {
        column_parents.push(if parents {
            parent(site, &col_groups, &column.labels, column.named, &rows)?
        } else {
            Vec::new()
        });
    }
    // With several value columns and one function, the total and subtotal columns are blank.
    let blank_totals = values.cols > 1 && functions.list.len() == 1;
    let pair_names: Vec<CalcValue> = pairs.iter().map(|&(_, f)| functions.names[f].clone()).collect();
    let value_name = |v: usize| if has_header { values.rows[0][v].clone() } else { text(&format!("Value {}", v + 1)) };
    // Laid down over several value columns, a column of its own names each row's value column, so
    // no header row names them.
    let named_down = down && values.cols > 1;
    // The header rows: with headers shown, one row naming the column fields together above the
    // first group's column; a row of labels per column field; a row of function names where
    // several are laid across; with headers shown, a row of the value columns' names; and the row fields'
    // names in the lead of the last of these rows (Excel 16.0.20625, sweep280 lookup r13 C-piv:
    // `=PIVOTBY(P1:P6,R1:S6,T1:T6,VSTACK(SUM,MIN),3,0,,0)` is ||Col, Col2|||, ||u|u|v|v,
    // ||1|2|1|2, Reg||Amt|Amt|Amt|Amt; over T1:U6 the Amt row is gone and Reg leads the 1|2|1|2
    // row; `=PIVOTBY(P1:P6,R1:R6,T1:U6,HSTACK(SUM,MIN),3,0,,0)` is |Col|||, |u|u|v|v,
    // |SUM|MIN|SUM|MIN, Reg|Amt|Qty|Amt|Qty). With no column fields there are no names to show,
    // so no such row (fx-fn-uc5-4: `=PIVOTBY(E1:E7,,I1:I7,SUM,3)` is Region|Val over East|60,
    // West|95, Total|155; with 2 Row Field 1|Value 1; `=PIVOTBY(,,I1:I7,SUM,3)` is Val over 155).
    if show && kc > 0 {
        let name = |c: usize| if has_header { col_fields.rows[0][c].clone() } else { text(&format!("Column Field {}", c + 1)) };
        // The names are joined as text, ", " between them: each header is read as & reads it (a
        // number as its text, TRUE and FALSE as those words), a blank or empty header adds nothing,
        // and the first header that is an error is the cell (Excel 16.0, 2026-12-20, sweep280 cfr2
        // fx-fn-uc5-1, with B1 "Col", C1 5: `=PIVOTBY(A1:A5,B1:C5,D1:D5,SUM,3)` names "Col, 5";
        // headers 1/3 and TRUE give "Col, 0.333333333333333" and "Col, TRUE"; a blank or "" header
        // gives "Col", two blanks ""; #N/A then #DIV/0! gives #N/A; one field headed 5 is the text
        // "5", TYPE 2).
        let mut units: Vec<u16> = Vec::new();
        let mut names = None;
        for c in 0..kc {
            let header = name(c);
            match site.text(0, &header) {
                Ok(part) if part.is_empty() => {}
                Ok(part) => {
                    if !units.is_empty() {
                        units.extend(", ".encode_utf16());
                    }
                    units.extend_from_slice(&part);
                }
                Err(Exit::Error(code)) => {
                    names = Some(CalcValue::error(code));
                    break;
                }
                Err(_) => return Err(site.not_modelled(Some(1))),
            }
        }
        let names = names.unwrap_or_else(|| CalcValue::text(ExcelText::from_utf16_code_units(units)));
        let mut header = vec![text(""); kr];
        // The names sit above the column of the group first in the fields' order (see the sort
        // above); totals put first stay blank above (Excel 16.0.20527, 2026-11-16, Touchstone sheet
        // cases: `=PIVOTBY(A1:A9,B1:B9,C1:C9,SUM,3,0,,-1)` names Product above Apples).
        let first = columns
            .iter()
            .position(|column| column.group.is_some_and(|g| Some(col_groups[g].1[0]) == named_first));
        let before = first.unwrap_or(0) * width;
        header.extend(std::iter::repeat_n(text(""), before));
        header.push(names);
        header.extend(std::iter::repeat_n(text(""), columns.len() * width - 1 - before));
        out.push(header);
    }
    for level in 0..kc {
        let mut header = vec![text(""); kr];
        for column in &columns {
            for _ in 0..width {
                header.push(column.labels[level].clone());
            }
        }
        out.push(header);
    }
    if (functions.list.len() > 1 || functions.labelled) && !down {
        let mut header = vec![text(""); kr];
        for _ in &columns {
            header.extend(pair_names.iter().cloned());
        }
        out.push(header);
    }
    if show && !named_down {
        let mut header = vec![text(""); kr];
        for _ in &columns {
            header.extend(pairs.iter().map(|&(v, _)| value_name(v)));
        }
        out.push(header);
    }
    // The row fields' names lead the last header row; laid down with no column fields, they head a
    // row of their own, as GROUPBY's. With no row fields there are no names, and no row for them
    // (Excel 16.0, sweep280 cfr2 B21-arrays: `=PIVOTBY(,,G1:H5,VSTACK(SUM,MAX),3)` is SUM|Val|100
    // over MAX|Qty|4, while `=PIVOTBY(D1:D5,,G1:H5,VSTACK(SUM,MAX),3)` has Reg||| on top).
    if show && kr > 0 {
        if out.is_empty() {
            out.push(vec![text(""); kr + columns.len() * width]);
        }
        let last = out.last_mut().expect("a header row");
        for (c, cell) in last.iter_mut().take(kr).enumerate() {
            *cell = if has_header { row_fields.rows[0][c].clone() } else { text(&format!("Row Field {}", c + 1)) };
        }
    }
    let headers = out.len();
    let row_lines = lines(site, &row_groups, kr, row_depth, &rows)?;
    let mut row_parents = Vec::with_capacity(row_lines.len());
    for line in &row_lines {
        row_parents.push(if parents { parent(site, &row_groups, &line.labels, line.named, &rows)? } else { Vec::new() });
    }
    // The cells are worked column by column, the grand total's column first, and in each column the
    // grand total row first ([`worked_order`]; Excel 16.0.20625, eval1 q4, a and c under x, b and d
    // under y: `=PIVOTBY(G1:G4,H1:H4,I1:I4,SUM,0,0,-1,0)`, rows d, c, b, a, is #NUM! at c x, the
    // first cell of the first column that holds a row, not at d y).
    if (row_lines.len() as u64).saturating_mul(columns.len() as u64).saturating_mul(width as u64) > super::kit::GRID_LIMIT {
        return Err(site.not_modelled(None));
    }
    let mut cells = vec![vec![Vec::with_capacity(width); columns.len()]; row_lines.len()];
    for c in worked_order(&columns) {
        let (column, col_parent) = (&columns[c], &column_parents[c]);
        for r in worked_order(&row_lines) {
            let (line, row_parent) = (&row_lines[r], &row_parents[r]);
            let members = intersect(&line.members, &column.members);
            let blank = members.is_empty() || (column.grand || column.subtotal) && blank_totals;
            // The place of a total: a line in the other axis' total, or in an axis of no fields.
            let place = match (line.named, column.named) {
                (_, 0) => Some(Place::of(true, line.named, &line.members)),
                (0, _) => Some(Place::of(false, column.named, &column.members)),
                _ => None,
            };
            if blank || pairs.is_empty() {
                cells[r][c] = vec![text(""); width];
                continue;
            }
            for (p, &(v, f)) in pairs.iter().enumerate() {
                let mut work = || {
                    let rel = relative((&line.members, row_parent), (&column.members, col_parent));
                    aggregate(site, sv, calls, &functions.list[f], &values, v, &members, &rel)
                };
                cells[r][c].push(match place {
                    Some(place) => totals.at(place, p, work)?,
                    None => work()?,
                });
            }
        }
    }
    // With neither row fields nor values there is nothing below the column labels (eval1 q4 and q5:
    // `=PIVOTBY(,{1;2},,SUM,0)` is 1|2|Total, `..,SUM,0,,,0)` 1|2).
    let body = kr > 0 || np > 0;
    for (line, cells) in row_lines.iter().zip(cells).filter(|_| body) {
        out.push(line.labels.iter().cloned().chain(cells.into_iter().flatten()).collect());
    }
    if down {
        let columns: Vec<CalcValue> = pairs.iter().map(|&(v, _)| value_name(v)).collect();
        out = laid_down(out, headers, kr, np, &pair_names, (show && named_down).then_some(columns.as_slice()));
    }
    for row in &mut out {
        for cell in row.iter_mut() {
            if matches!(cell.core_ref(), CoreRef::Missing) {
                *cell = text("");
            }
        }
    }
    result(out)
}

ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    // dc-h9u: ROWS(GROUPBY(...)) and ROWS(PIVOTBY(...)) lift field and filter expressions.
    1 groupby_resume => groupby_task;
    2 pivotby_resume => pivotby_task;
}
