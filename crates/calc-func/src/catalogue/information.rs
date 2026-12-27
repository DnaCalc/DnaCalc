//! The information family fragment: the IS functions, TYPE, N, NA and ERROR.TYPE, and their
//! kernels.
//!
//! Parameter classes follow where Excel inserts `@` (implicit intersection) before a range given to
//! a legacy formula (a workbook cell without dynamic-array metadata). It does for the argument of
//! ISBLANK, ISERR, ISERROR, ISNA, ISNUMBER, ISTEXT, ISNONTEXT, ISLOGICAL and ERROR.TYPE, so each
//! takes a value and the caller dereferences a reference to one cell before the call. It does not
//! for ISREF, ISEVEN, ISODD and N, so these take a value or a reference and read a reference here,
//! through the services' cell reader, where a cell the reader does not visit is blank. TYPE takes a
//! value or a reference too: Excel inserts `@` before its range of one area but not before a
//! reference of several areas. ISFORMULA takes a reference only.
//!
//! ISEVEN, ISODD and N apply to each element of an array argument, giving the array of the
//! results (dc-b1l, measured in Excel 16.0.20430 on 2026-10-25 as dynamic-array formulas:
//! `=COLUMNS(ISEVEN({2,3}))` is 2 and `=INDEX(N({5,6}),1,2)` is 6); a legacy formula then takes
//! the array's first element at its root (`=ISEVEN({2,3})` TRUE, `=N({5,6})` 5, the corpus's
//! dc-nzpw rows). TYPE gives 64 and ISREF FALSE for an array. Any other array argument is refused
//! as not modelled: Excel loads it in a legacy formula with `@` (its first element), and in a
//! dynamic-array formula array evaluation applies the function to it; both are array evaluation's
//! (dc-m3u). So is a callable argument, whose worksheet-visible core is #CALC! but
//! which no cell holds (LAMBDA, dc-m3u), and an omitted one: Excel refuses `=ISBLANK()`,
//! `=ISEVEN()`, `=TYPE()` and such calls with nothing between the parentheses at entry, so no Excel
//! result exists for one. A number that is not finite is no worksheet value and is refused.
//!
//! #BLOCKED!, #CONNECT! and #BUSY! are read like every other worksheet error: ISERROR and ISERR are
//! TRUE, ISNA and ISBLANK FALSE, TYPE 16, and N gives the error. ERROR.TYPE gives 10 for #CONNECT!
//! and 11 for #BLOCKED!, the numbers in the sequence Microsoft's ERROR.TYPE documentation continues
//! from #SPILL! (9) to #FIELD! (13) and #CALC! (14), which the capture measures. No formula known
//! to give #BLOCKED! or #CONNECT! runs offline, and Excel refuses to enter either as a literal, so
//! no capture measures these rows.
//!
//! ISFORMULA asks the host which cells of the first area hold formulas
//! ([`crate::HostFacts::is_formula`] or [`crate::HostFacts::formula_kinds`]).
//! Without those host facts the call is refused as not modelled.

use super::FunctionId;
use super::aggregate::{read_reference, reader};
use crate::call::{EvalServices, FunctionFault};
use crate::coerce;
use crate::kernel::{Exit, Site, Step};
use crate::value::{CalcArray, CalcValue, CoreRef, GridArea, ReferenceLike, WorksheetErrorCode};

use calc_catalogue::information::{
    CODE, ENTRIES as DECLARATIONS, ERROR_TYPE, ISBLANK, ISERR, ISERROR, ISEVEN, ISFORMULA,
    ISLOGICAL, ISNA, ISNONTEXT, ISNUMBER, ISODD, ISREF, ISTEXT, N, NA, TYPE,
};

attach_eager_family! {
    code: CODE; declarations: DECLARATIONS;
    ISBLANK => isblank;
    ISERR => iserr;
    ISERROR => iserror;
    ISNA => isna;
    ISNUMBER => isnumber;
    ISTEXT => istext;
    ISNONTEXT => isnontext;
    ISLOGICAL => islogical;
    ISEVEN => iseven;
    ISODD => isodd;
    ISREF => isref;
    ISFORMULA => isformula;
    TYPE => type_of;
    N => n;
    NA => na;
    ERROR_TYPE => error_type;
}

/// The argument's worksheet value, or the refusal of a value no kernel here reads: an array
/// (lifted or intersected by array evaluation) and a number that is not finite. A LAMBDA's
/// parameter left out is a blank (Excel 16.0.20625, sweep280 omit1: `=LAMBDA([x],ISBLANK(x))()`
/// is TRUE, ISNUMBER and ISREF of it FALSE, TYPE 1, N 0).
fn scalar<'v>(site: &Site<'_>, value: &'v CalcValue) -> Step<CoreRef<'v>> {
    match value.core_ref() {
        // A picture, or a function or LAMBDA value, is no error, number, text, logical or blank:
        // every IS function is FALSE but ISNONTEXT (ISERROR measured; see crate::fetch; dc-effu3,
        // Excel 16.0.20625.20174: ISERROR(RATE) FALSE, ISNONTEXT(RATE) TRUE, ERROR.TYPE(RATE) #N/A).
        _ if value.image_value().is_some() || value.callable_value().is_some() => Ok(CoreRef::Missing),
        CoreRef::Missing => Ok(CoreRef::Empty),
        CoreRef::Array(_) => Err(site.not_modelled(Some(0))),
        CoreRef::Number(n) if !n.is_finite() && !value.is_excel_overflow() => {
            Err(site.not_modelled(Some(0)))
        }
        core => Ok(core),
    }
}

/// An IS predicate: `holds` applied to the argument's value as [`scalar`] gives it, which is not
/// converted (a number held as text is text, as Microsoft's IS functions page states). The caller
/// has dereferenced a reference to one cell, so a blank cell arrives as the empty value.
fn predicate(
    id: FunctionId,
    arguments: &[CalcValue],
    services: &EvalServices<'_>,
    holds: fn(CoreRef<'_>) -> bool,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(id, services);
    Site::finish(scalar(&site, &arguments[0]).map(|core| CalcValue::logical(holds(core))))
}

/// ISBLANK: TRUE for a blank cell alone. Empty text, whether a cell holds it as a constant or a
/// formula gives it, is text and not blank.
fn isblank(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    predicate(ISBLANK, arguments, services, |core| {
        matches!(core, CoreRef::Empty)
    })
}

/// ISERR: TRUE for every worksheet error but #N/A. Microsoft's page names no error; Excel gives
/// TRUE for #GETTING_DATA, #CALC!, #FIELD!, #SPILL! and #BUSY! too.
fn iserr(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    predicate(
        ISERR,
        arguments,
        services,
        |core| matches!(core, CoreRef::Error(code) if code != WorksheetErrorCode::NA),
    )
}

/// ISERROR: TRUE for every worksheet error, the newer ones as ISERR reads them.
fn iserror(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    predicate(ISERROR, arguments, services, |core| {
        matches!(core, CoreRef::Error(_))
    })
}

/// ISNA: TRUE for #N/A alone.
fn isna(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    predicate(ISNA, arguments, services, |core| {
        matches!(core, CoreRef::Error(WorksheetErrorCode::NA))
    })
}

/// ISNUMBER: TRUE for a number; number text and logicals are not numbers here.
fn isnumber(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    predicate(ISNUMBER, arguments, services, |core| {
        matches!(core, CoreRef::Number(_))
    })
}

/// ISTEXT: TRUE for text, empty text included.
fn istext(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    predicate(ISTEXT, arguments, services, |core| {
        matches!(core, CoreRef::Text(_))
    })
}

/// ISNONTEXT: TRUE for anything but text: a blank cell and an error included.
fn isnontext(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    predicate(ISNONTEXT, arguments, services, |core| {
        !matches!(core, CoreRef::Text(_))
    })
}

/// ISLOGICAL: TRUE for TRUE and FALSE; their text is text.
fn islogical(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    predicate(ISLOGICAL, arguments, services, |core| {
        matches!(core, CoreRef::Logical(_))
    })
}

/// ISREF: TRUE for a reference, of any number of cells or areas, blank cells included; FALSE for
/// every other value, an array and an error among them. Nothing is read.
fn isref(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(ISREF, services);
    let argument = &arguments[0];
    let step = match argument.core_ref() {
        CoreRef::Reference(_) => Ok(CalcValue::logical(true)),
        CoreRef::Array(_) => Ok(CalcValue::logical(false)),
        _ => scalar(&site, argument).map(|_| CalcValue::logical(false)),
    };
    Site::finish(step)
}

/// The most cells ISFORMULA and FORMULATEXT answer one by one: the engine's budget for cells
/// read into memory ([`super::kit::GRID_LIMIT`], sixteen whole columns), which Excel does not have
/// (Excel 16.0.20625, sweep280 fx-fn-bhq-1: `=LET(f,ISFORMULA(A:E),COLUMNS(f))` is 5); a larger
/// range is refused. A result this large is placed as any other, so `=ISFORMULA(C:D)` at H10 is
/// #SPILL! by the placement check (Excel 16.0.20527, Touchstone 2026-11-16, reference-info).
pub(crate) const PER_CELL_LIMIT: u64 = super::kit::GRID_LIMIT;

/// ISFORMULA asks the host about each cell of the first reference area.
/// The call interface requires a reference, as Excel does at entry.
fn isformula(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(ISFORMULA, services);
    let (cell, area) = match arguments[0].core_ref() {
        CoreRef::Reference(reference) => (reference.areas()[0].first(), reference.areas()[0]),
        _ => return Site::finish(Err(site.not_modelled(Some(0)))),
    };
    // Excel 20625 (dc-mlhgn): even in a union the entire first area
    // spills. ISFORMULA((A5:A6,B1:B2)) gives two rows, as does FORMULATEXT.
    if area.cell_count() > PER_CELL_LIMIT {
        return Site::finish(Err(site.not_modelled(Some(0))));
    }
    if area.cell_count() > 1 {
        let (rows, cols) = (area.row_count() as usize, area.column_count() as usize);
        let cells = if services
            .host()
            .is_some_and(|host| host.is_external_sheet(area.sheet()))
        {
            vec![CalcValue::error(WorksheetErrorCode::NA); rows * cols]
        } else {
            match services.host().and_then(|host| host.formula_kinds(area)) {
                Some(kinds) => kinds.into_iter().map(CalcValue::logical).collect(),
                None => return Site::finish(Err(site.not_modelled(Some(0)))),
            }
        };
        return Site::finish(
            crate::value::CalcArray::new(crate::value::ArrayShape { rows, cols }, cells)
                .map(CalcValue::array)
                .ok_or_else(|| site.not_modelled(Some(0))),
        );
    }
    // dc-ylr: Excel gives ISFORMULA of a reference to a closed workbook #N/A.
    if services
        .host()
        .is_some_and(|host| host.is_external_sheet(cell.sheet()))
    {
        return Site::finish(Ok(CalcValue::error(WorksheetErrorCode::NA)));
    }
    let known = services.host().and_then(|host| host.is_formula(cell));
    Site::finish(
        known
            .map(CalcValue::logical)
            .ok_or_else(|| site.not_modelled(Some(0))),
    )
}

/// ISEVEN: whether the number, truncated toward zero, is even.
fn iseven(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(ISEVEN, services);
    Site::finish(each(
        &site,
        &arguments[0],
        services,
        |site, value, services| odd(site, value, services).map(|odd| CalcValue::logical(!odd)),
    ))
}

/// ISODD: whether the number, truncated toward zero, is odd.
fn isodd(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(ISODD, services);
    Site::finish(each(
        &site,
        &arguments[0],
        services,
        |site, value, services| odd(site, value, services).map(CalcValue::logical),
    ))
}

/// `apply` to the argument, or to each element of an array argument, giving the array of the
/// results with each element's error in its place (see the module documentation). An element
/// whose result is refused refuses the call.
pub(super) fn each(
    site: &Site<'_>,
    argument: &CalcValue,
    services: &mut EvalServices<'_>,
    apply: fn(&Site<'_>, &CalcValue, &mut EvalServices<'_>) -> Step<CalcValue>,
) -> Step<CalcValue> {
    let CoreRef::Array(array) = argument.core_ref() else {
        return apply(site, argument, services);
    };
    // A function or LAMBDA value is never an array here: its core is #CALC! (calc-value
    // `CalcValue::callable`), so it reached `apply` above (`=ISEVEN(LAMBDA(x,x))` is #VALUE!).
    let mut cells = Vec::with_capacity(array.cell_count());
    for element in array.iter_row_major() {
        // A cell that holds an array (GROUPBY's over LAMBDA(x,x)) is read as its first element
        // (Excel 16.0.20625, sweep280 whole r11 nt1: `=N(GROUPBY({"a";"a";"b"},{5;2;3},LAMBDA(x,x),0,0))`
        // spills 0|5;0|3, `=T(GROUPBY({"p";"p";"q"},{"u";"v";"w"},LAMBDA(x,x),0,0))` p|u;q|w; r13
        // S20: `=ISEVEN(GROUPBY({"a";"a";"b"},{1;2;3},LAMBDA(x,x),0,0))` spills #VALUE!|FALSE;
        // #VALUE!|FALSE and ISODD's #VALUE!|TRUE;#VALUE!|TRUE), and so is an array held in that
        // first element, as N reads it ([`n_of`]).
        let mut element = element;
        while let Some(held) = element.as_array() {
            element = held.get(0, 0).expect("a non-empty array");
        }
        cells.push(match apply(site, element, services) {
            Ok(value) => value,
            Err(Exit::Error(code)) => CalcValue::error(code),
            Err(fault) => return Err(fault),
        });
    }
    // The array is worked out element by element, as a lifted function's is (Excel 16.0.20625,
    // sweep280 whole r11 la2: `=ROWS(LAMBDA(v,N(v))(t))` is 5 for t standing for five rows); over a
    // box it has no one value, over a value box it is a value box (`CalcArray::over_box`; Excel
    // 16.0.20625, sweep280 whole r13 bx4, r14 op2: `=N(B)` #VALUE! while `=SUM(N(B))` is 7 for B
    // the box {6;1}, `=ROWS(N(B+0))` 2 while `=SUM(N(B+0))` is 6 for B {6;5}).
    let worked = CalcArray::new(array.shape(), cells).ok_or_else(|| site.not_modelled(Some(0)))?;
    Ok(CalcValue::array(over_array(array, worked)))
}

/// `worked`, what a function that reads its argument itself worked out element by element over
/// `array`: given no one value over a box or such an array, a value box over a value box (see
/// `CalcArray::over_box`).
pub(super) fn over_array(array: &CalcArray, worked: CalcArray) -> CalcArray {
    if array.is_value_boxed() {
        worked.value_boxed()
    } else if array.is_boxed() || array.is_over_box() {
        worked.over_box()
    } else {
        worked
    }
}

/// Excel's tolerance for ISEVEN and ISODD, which no page states: the number's magnitude plus this,
/// rounded once to binary64, is truncated, so a number less than about 1e-10 below an integer
/// counts as that integer.
const PARITY_TOLERANCE: f64 = 1e-10;

/// Whether the argument of ISEVEN or ISODD is odd. A reference to one cell is read as the cell's
/// value; a reference of several areas is #VALUE!, and so is a range of several cells, in a legacy
/// formula placed within the range's rows (no intersection) and in a dynamic-array formula (no
/// lifting) alike.
/// The value is read as a number through worksheet coercion, number text included (Excel reads
/// text such as "2" and "1e3" both typed and in a cell), except that a logical is #VALUE!, typed
/// or in a cell, as Microsoft's page says of a value that is not numeric; a blank cell is 0 and an
/// error is the result. The number is read where a whole number is wanted, so Excel's number past
/// the largest double, of either sign, is the most negative whole number, which is even (Excel
/// 16.0.20625, sweep280 cfr2 N03 and whole r7 int1, B2 = ROUND(8E+307*2,-308), B3 its negative:
/// ISODD(B2) and ISODD(B3) FALSE, ISEVEN(B2) and ISEVEN(B3) TRUE). The magnitude plus
/// [`PARITY_TOLERANCE`] is an arithmetic site, which rounds; its truncation toward zero and the
/// remainder by 2 are exact. Every binary64 of 2^53 or more is an even integer.
fn odd(site: &Site<'_>, argument: &CalcValue, services: &mut EvalServices<'_>) -> Step<bool> {
    let value = match argument.core_ref() {
        CoreRef::Reference(reference) => match one_cell(reference) {
            Some(area) => referenced(site, area, services)?,
            None => return Err(Exit::Error(WorksheetErrorCode::Value)),
        },
        _ => argument.clone(),
    };
    let number = match scalar(site, &value)? {
        CoreRef::Logical(_) => return Err(Exit::Error(WorksheetErrorCode::Value)),
        _ => site.whole_number_argument(0, &value)?,
    };
    Ok(site.add(number.abs(), PARITY_TOLERANCE)?.trunc() % 2.0 != 0.0)
}

/// TYPE: 1 for a number or a blank cell, 2 for text (empty text included), 4 for a logical, 16
/// for an error and 64 for an array; Microsoft's page lists all but the blank cell. A reference to
/// one cell gives the type of the cell's value, and a reference of several areas is 16. A reference
/// to one area of several cells is 64, as an array: Excel 16.0.20527 gives 64 for the
/// dynamic-array formulas `=TYPE(A101:A103)` and `=TYPE(A101:B101)` and for the legacy
/// `=SUMPRODUCT(TYPE(A101:A103))` (dc-b1l, through COM, 2026-10-30); elsewhere a legacy formula
/// intersects it first (`=TYPE(@A101:A103)`, calc-fml). A picture, a function and a LAMBDA value
/// are compound data, 128 ([`type_code`]). #BLOCKED! and #CONNECT! are errors like any other, 16
/// (see the module documentation).
fn type_of(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(TYPE, services);
    let argument = &arguments[0];
    let step = match argument.core_ref() {
        // Any array, one of one value too; where TYPE takes an array a group's cell holds as one
        // value, calc-fml gives it that value (Excel 16.0.20625, eval1 q12 and q15, B the box
        // {3,9,4}: `=TYPE(B)` 1, `=SUMPRODUCT(TYPE(B))` and `=SUMPRODUCT(TYPE(INDEX(5,0,0)))` 64).
        CoreRef::Array(_) => Ok(64.0),
        CoreRef::Reference(reference) if reference.area_count() > 1 => Ok(16.0),
        CoreRef::Reference(reference) => match one_cell(reference) {
            Some(area) => {
                referenced(&site, area, services).and_then(|value| type_code(&site, &value))
            }
            None => Ok(64.0),
        },
        _ => type_code(&site, argument),
    };
    Site::finish(step.map(CalcValue::number))
}

fn type_code(site: &Site<'_>, value: &CalcValue) -> Step<f64> {
    // A picture: TYPE(IMAGE(...)) is 128 (crate::fetch); so is a function or LAMBDA value
    // (dc-effu3: TYPE(RATE) and TYPE(LAMBDA(x,x)) are 128).
    if value.image_value().is_some() || value.callable_value().is_some() {
        return Ok(128.0);
    }
    Ok(match scalar(site, value)? {
        CoreRef::Number(_) | CoreRef::Empty => 1.0,
        CoreRef::Text(_) => 2.0,
        CoreRef::Logical(_) => 4.0,
        CoreRef::Error(_) => 16.0,
        CoreRef::Missing | CoreRef::Array(_) | CoreRef::Reference(_) => {
            return Err(site.not_modelled(Some(0)));
        }
    })
}

/// N: a number as it is, TRUE as 1 and FALSE as 0, an error as itself, and anything else, text
/// and a blank cell among them, as 0 (Microsoft's page; a date is a number here). A reference is
/// read at the first cell of its first area, of any size: Excel loads a range given to N without
/// `@`, and reads its first cell in a legacy formula placed within the range's rows and in a
/// dynamic-array formula alike. Computed subnormals retain their bits (dc-1943 Q1).
fn n(arguments: &[CalcValue], services: &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault> {
    let argument = &arguments[0];
    let site = Site::new(N, services);
    Site::finish(each(&site, argument, services, n_of))
}

/// N of one argument or array element. An element that holds an array (a GROUPBY or PIVOTBY
/// cell holding its LAMBDA's array) is read at its first element (Excel 16.0.20625, sweep280
/// money r10 L1: `=N(GROUPBY({"a";"a";"b"},{1;2;3},LAMBDA(x,x),0,0))` spills 0, 1; 0, 3, with
/// {TRUE;FALSE} there 1, with {"x";"y"} 0 and with {#DIV/0!;2} #DIV/0!).
fn n_of(site: &Site<'_>, argument: &CalcValue, services: &mut EvalServices<'_>) -> Step<CalcValue> {
    let value = match argument.core_ref() {
        CoreRef::Reference(reference) => {
            let first = GridArea::cell(reference.areas()[0].first());
            referenced(site, first, services)?
        }
        _ => argument.clone(),
    };
    // A picture reads as #VALUE! here (crate::fetch), and so does a function value (dc-effu3).
    if value.image_value().is_some() || value.callable_value().is_some() {
        return Err(Exit::Error(WorksheetErrorCode::Value));
    }
    // An element that holds a group array is read as its first element (see above; also
    // sweep280 text/r10 group1.txt: N(TAKE(..,1,-1)) is 1).
    if let CoreRef::Array(group) = value.core_ref() {
        return n_of(site, group.get(0, 0).expect("a non-empty array"), services);
    }
    scalar(site, &value).and_then(|core| match core {
        CoreRef::Number(_) if value.is_excel_overflow() => Ok(value.clone()),
        CoreRef::Number(x) if x.is_subnormal() => Ok(value.clone()),
        CoreRef::Number(x) => site
            .argument(0, coerce::operand(x))
            .and_then(|x| site.number(x)),
        CoreRef::Logical(b) => Ok(CalcValue::number(if b { 1.0 } else { 0.0 })),
        CoreRef::Error(code) => Err(Exit::Error(code)),
        CoreRef::Text(_) | CoreRef::Empty => Ok(CalcValue::number(0.0)),
        CoreRef::Missing | CoreRef::Array(_) | CoreRef::Reference(_) => {
            Err(site.not_modelled(Some(0)))
        }
    })
}

/// NA: the error #N/A. It takes no argument; the arity refuses any.
fn na(_: &[CalcValue], _: &mut EvalServices<'_>) -> Result<CalcValue, FunctionFault> {
    Ok(CalcValue::error(WorksheetErrorCode::NA))
}

/// ERROR.TYPE: the number of an error ([`error_type_number`]), and #N/A for any other value. Text of more than 255
/// UTF-16 code units is read as #VALUE!, so it gives 3, as a single value, in a range and in an array (Excel
/// 16.0.20729, 27 December 2026, engine cases lifted-text-readers and lifted-text-fresh: `=ERROR.TYPE(A2)` is 3 with
/// 256 or 300 characters in A2, #N/A with 254 or 255), while ISERROR and the other IS functions take the text whole.
fn error_type(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(ERROR_TYPE, services);
    let step = scalar(&site, &arguments[0]).and_then(|core| match core {
        CoreRef::Error(code) => Ok(CalcValue::number(f64::from(error_type_number(code)))),
        CoreRef::Text(text) if text.len_utf16_code_units() > 255 => {
            Ok(CalcValue::number(f64::from(error_type_number(WorksheetErrorCode::Value))))
        }
        _ => Err(Exit::Error(WorksheetErrorCode::NA)),
    });
    Site::finish(step)
}

/// The number ERROR.TYPE gives an error. Microsoft's page lists #NULL! to #GETTING_DATA as 1 to 8;
/// Excel gives #SPILL! 9, #FIELD! 13, #CALC! 14 and #BUSY! 0; #CONNECT! 10 and #BLOCKED! 11 are
/// the numbers Microsoft's documentation continues the sequence with (the module documentation).
/// It is also the place of an error among errors where XMATCH, SORT, SORTBY and GROUPBY order two
/// errors (Excel 16.0.20625, sorterr.txt: `=SORT(F1:F10)` gives #NULL!, #DIV/0!, #VALUE!, #REF!,
/// #NAME?, #NUM!, #N/A, #FIELD!, #CALC!).
pub(super) fn error_type_number(code: WorksheetErrorCode) -> u8 {
    use WorksheetErrorCode as W;
    match code {
        W::Busy => 0,
        W::Null => 1,
        W::Div0 => 2,
        W::Value => 3,
        W::Ref => 4,
        W::Name => 5,
        W::Num => 6,
        W::NA => 7,
        W::GettingData => 8,
        W::Spill => 9,
        W::Connect => 10,
        W::Blocked => 11,
        W::Field => 13,
        W::Calc => 14,
    }
}

/// The one area of `reference` when it is a single cell.
fn one_cell(reference: &ReferenceLike) -> Option<GridArea> {
    match reference.areas() {
        [area] if area.cell_count() == 1 => Some(*area),
        _ => None,
    }
}

/// The value of the cell `area` names, as the services' cell reader supplies it: the empty value
/// for a cell it does not visit. The reference is argument 0.
pub(super) fn referenced(
    site: &Site<'_>,
    area: GridArea,
    services: &mut EvalServices<'_>,
) -> Step<CalcValue> {
    let cells = reader(site, services, 0)?;
    let mut value = CalcValue::empty();
    read_reference(
        site,
        cells,
        &ReferenceLike::area(area),
        0,
        &mut |_, _, held| {
            value = held.clone();
            Ok(())
        },
    )?;
    Ok(value)
}
