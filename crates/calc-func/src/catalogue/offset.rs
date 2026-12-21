//! The reference-offset family fragment: OFFSET, and ISOMITTED, which LAMBDA parameters need.
//!
//! Ported from OxFunc `crates/oxfunc_core/src/functions/offset.rs` (`eval_offset_surface`), which
//! shifts reference text through a provider of reference text; here the reference is calc-value's
//! typed area and the shift is computed directly. Where OxFunc and Excel differ, Excel's measured
//! behaviour is kept (Excel 16.0 through COM, 2026-10-23):
//!
//! - `rows` and `cols` read as numbers, truncated; an omitted argument or a blank cell is 0
//!   (`=OFFSET(A1,,1)` is B1's value, and `=OFFSET(A1,G20,0)` over a blank G20 is A1's), where
//!   OxFunc gave #VALUE!.
//! - `height` and `width`, when given, are truncated; 0 is #REF!, and a negative one extends the
//!   area up or left from the shifted cell (`=OFFSET(A5,0,0,-2)` is A4:A5, a spill), where OxFunc
//!   gave #REF!. Omitted, they are the reference's own.
//! - A reference of more than one area is #VALUE!; an area that leaves the grid is #REF!.
//!
//! An array given to a numeric argument lifts in calc-fml, which owns lifting; this kernel
//! refuses one. OFFSET's result is a reference that the formula's own references do not name:
//! the caller learns what it read from the evaluator, as for INDIRECT.

#[cfg(test)]
use super::FunctionId;
use super::{CatalogueEntry, Family, Kernel, excel_hi16_zero};
use crate::call::{EvalServices, FunctionFault};
use crate::kernel::{Exit, Site, Step};
use crate::value::{
    CalcArray, CalcValue, CellKey, CoreRef, GridArea, MAX_COLUMNS, MAX_ROWS, ReferenceLike,
    WorksheetErrorCode,
};
use std::ops::ControlFlow;

use calc_catalogue::WorksheetDeclaration;
use calc_catalogue::offset::{CODE, ENTRIES as DECLARATIONS, ISOMITTED, OFFSET, TRIMRANGE};

const fn attach(data: WorksheetDeclaration) -> CatalogueEntry {
    let kernel = match data.id.raw() {
        x if x == OFFSET.raw() => Kernel::Eager(offset),
        x if x == ISOMITTED.raw() => Kernel::Eager(isomitted),
        x if x == TRIMRANGE.raw() => Kernel::Eager(trimrange),
        _ => panic!("a worksheet declaration has no attached kernel or refusal"),
    };
    CatalogueEntry {
        id: data.id,
        spelling: data.spelling,
        notation: data.notation,
        kind: data.kind,
        availability: data.availability,
        arity: data.arity,
        groups: data.groups,
        parameters: data.parameters,
        result: data.result,
        demand: data.demand,
        traits: data.traits,
        kernel,
    }
}

const ENTRIES: [CatalogueEntry; 3] = [
    attach(DECLARATIONS[0]),
    attach(DECLARATIONS[1]),
    attach(DECLARATIONS[2]),
];
const _: () = assert!(DECLARATIONS.len() == ENTRIES.len());
pub(super) const FAMILY: Family = Family {
    code: CODE,
    entries: &ENTRIES,
};

fn offset(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    // dc-ylr: Excel gives OFFSET of a reference to a closed workbook #VALUE!.
    let external = arguments[0].as_reference().is_some_and(|reference| {
        reference.areas().iter().any(|area| {
            services
                .host()
                .is_some_and(|host| host.is_external_sheet(area.sheet()))
        })
    });
    let positions_known = !services
        .cells()
        .is_some_and(|reader| !reader.reference_positions_known());
    let columns_known = !services
        .cells()
        .is_some_and(|reader| !reader.reference_columns_known());
    let site = Site::new(OFFSET, services);
    if external {
        return Site::finish(Err(Exit::Error(WorksheetErrorCode::Value)));
    }
    Site::finish(shifted(&site, arguments, positions_known, columns_known))
}

fn shifted(site: &Site<'_>, arguments: &[CalcValue], positions_known: bool, columns_known: bool) -> Step<CalcValue> {
    site.scalar_operands(arguments)?;
    let Some(reference) = arguments[0].as_reference() else {
        return Err(Exit::Error(WorksheetErrorCode::Value));
    };
    // The shifts and extents are read first, so their errors come before a reference of several
    // areas is #VALUE!, which comes before an extent of zero or an area off the grid is #REF!
    // (Excel 16.0.20625, sweep280 lookup r12 A13 and B-union: `=OFFSET((D1:D2,C1:C2),1/0,0)` is
    // #DIV/0!, `..,0,0,1,#N/A)` #N/A, `..,0,0,0)` and `..,-5,0)` #VALUE!).
    let rows = whole(site, 1, &arguments[1])?;
    let cols = whole(site, 2, &arguments[2])?;
    let height = given_extent(site, 3, arguments.get(3))?;
    let width = given_extent(site, 4, arguments.get(4))?;
    let [base] = reference.areas() else {
        return Err(Exit::Error(WorksheetErrorCode::Value));
    };
    let (height, height_negative) = extent(height, base.row_count());
    let (width, width_negative) = extent(width, base.column_count());
    // Excel reads both dimensions before deciding whether a zero extent is valid. Only an
    // extent that is exactly zero is #REF!; a fraction truncates to 0 afterwards (below).
    let (Some(height), Some(width)) = (height, width) else {
        return Err(Exit::Error(WorksheetErrorCode::Ref));
    };
    if !positions_known {
        return relocated(site, base, (rows, height, height_negative), (cols, width, width_negative), columns_known);
    }
    let top = i64::from(base.first().row()) + rows;
    let left = i64::from(base.first().column()) + cols;
    let (top, bottom) = span(top, height, height_negative);
    let (left, right) = span(left, width, width_negative);
    let on_grid = |low: i64, high: i64, max: u32| low >= 1 && high <= i64::from(max);
    if !on_grid(top, bottom, MAX_ROWS) || !on_grid(left, right, MAX_COLUMNS) {
        return Err(Exit::Error(WorksheetErrorCode::Ref));
    }
    let sheet = base.sheet();
    let corner = |row: i64, column: i64| {
        CellKey::new(sheet, row as u32, column as u32).expect("checked on the grid")
    };
    let area = GridArea::new(corner(top, left), corner(bottom, right))
        .expect("both corners lie on one sheet");
    // The answer is a cell when its height and its width are each 1 written in the formula
    // ([`CalcValue::written`]), or, given no argument at all, those of a cell base (Excel
    // 16.0.20625, sweep280 lookup r14 A-kind, D- to F-fresh, G-one and H-one, constants E2, G5, J5
    // and M5, shown by `=ROWS(-FORMULATEXT(..))`: OFFSET(E1,1,0), OFFSET(E2,0,0,1),
    // OFFSET(E2:F3,0,0,1,1), OFFSET(G5:G5,0,0,1,1), OFFSET(M5,0,0,+1,1), OFFSET(M5,0,0,(1),1),
    // OFFSET(M5,0,0,1E0,1) and OFFSET(M5,0,0,LET(h,1,h),1) are cells; OFFSET(E2:E2,0,0),
    // OFFSET(E2:E3,0,0,1), OFFSET(G5:G5,0,0,,1), OFFSET(J5,0,0,,), OFFSET(J5,0,0,1.5,1.9),
    // OFFSET(G5,0,0,-1,-1), OFFSET(INDIRECT("E2"),0,0) and, with L1 holding 1, OFFSET(M5,0,0,L1,1),
    // (M5,0,0,2-1,1), (M5,0,0,"1",1), (M5,0,0,TRUE,1), (M5,0,0,IF(TRUE,1),1), (M5,0,0,1,N(1)),
    // (P5,0,0,1,+LET(w,1,w)) and (P5,0,0,1,@1) areas).
    let one = |index: usize| match arguments.get(index) {
        None => reference.is_cell(),
        Some(value) => value.is_written() && value.as_number() == Some(1.0),
    };
    Ok(CalcValue::reference(if one(3) && one(4) {
        ReferenceLike::cell(area.first())
    } else {
        ReferenceLike::area(area)
    }))
}

/// OFFSET of a reference whose worksheet rows (and perhaps columns) the caller does not know: the
/// same area as for a known position, worked out relative to the reference. An area that leaves
/// the grid wherever the reference could stand is #REF!; one over the reference's own rows is that
/// area, in the columns it names when they are known (or are the reference's own); any other needs
/// the position and is refused.
fn relocated(
    site: &Site<'_>,
    base: &GridArea,
    (rows, height, height_negative): (i64, i64, bool),
    (cols, width, width_negative): (i64, i64, bool),
    columns_known: bool,
) -> Step<CalcValue> {
    let (top, bottom) = span(rows, height, height_negative);
    let (left, right) = span(cols, width, width_negative);
    // Whether some first row (or column) p of the base, with the base on the grid, puts
    // p + low to p + high on it.
    let fits = |low: i64, high: i64, own: u32, max: u32| {
        let max = i64::from(max);
        (1 - low).max(1) <= (max - high).min(max - i64::from(own) + 1)
    };
    let first_column = i64::from(base.first().column());
    let columns_fit = if columns_known {
        first_column + left >= 1 && first_column + right <= i64::from(MAX_COLUMNS)
    } else {
        fits(left, right, base.column_count(), MAX_COLUMNS)
    };
    if !fits(top, bottom, base.row_count(), MAX_ROWS) || !columns_fit {
        return Err(Exit::Error(WorksheetErrorCode::Ref));
    }
    let own_rows = (top, bottom) == (0, i64::from(base.row_count()) - 1);
    let own_columns = (left, right) == (0, i64::from(base.column_count()) - 1);
    if !own_rows || !(columns_known || own_columns) {
        return Err(site.not_modelled(Some(0)));
    }
    let corner = |row: u32, offset: i64| {
        CellKey::new(base.sheet(), row, (first_column + offset) as u32).expect("checked on the grid")
    };
    let area = GridArea::new(corner(base.first().row(), left), corner(base.last().row(), right))
        .expect("both corners lie on one sheet");
    Ok(CalcValue::reference(ReferenceLike::area(area)))
}

/// Argument `index` read as a whole number ([`Site::whole_number_argument`]) and truncated toward
/// zero; a value beyond any grid offset is kept large enough to leave the grid.
fn whole(site: &Site<'_>, index: usize, value: &CalcValue) -> Step<i64> {
    let n = site.whole_number_argument(index, value)?.trunc();
    Ok(n.clamp(-4_000_000.0, 4_000_000.0) as i64)
}

/// The height or width argument `index` read as a whole number ([`Site::whole_number_argument`]),
/// or `None` when it is not given.
fn given_extent(site: &Site<'_>, index: usize, value: Option<&CalcValue>) -> Step<Option<f64>> {
    match value {
        Some(value) if !value.is_missing() => site.whole_number_argument(index, value).map(Some),
        _ => Ok(None),
    }
}

/// An extent `given` ([`given_extent`]), truncated, with the sign of the value given: the
/// reference's own `own` when it is not given, and `None` for an extent that is zero as Excel
/// tests a number for zero, its top 16 bits clear ([`excel_hi16_zero`]): 0 and a positive
/// subnormal below 2^-1026, where 1E-300 is a fraction (Excel 16.0.20625, cfr2 B06-aggregate,
/// C4 = 2^-1022*(1+2^-52)-2^-1022, the least subnormal: `=ROWS(OFFSET(A2,0,0,C4,1))` is #REF!).
/// Zero is checked after both dimensions have been read.
fn extent(given: Option<f64>, own: u32) -> (Option<i64>, bool) {
    match given {
        None => (Some(i64::from(own)), false),
        Some(n) if n == 0.0 || excel_hi16_zero(n) => (None, false),
        Some(n) => (Some(n.trunc().clamp(-4_000_000.0, 4_000_000.0) as i64), n < 0.0),
    }
}

/// The first and last row (or column) of an extent of `size` from `start`: down or right when the
/// extent given was positive, up or left when it was negative. Excel computes the far edge as
/// `start + size - 1` (or `start + size + 1`) from the truncated size, so a fraction between -1
/// and 1 (size 0) names two cells: `start` and the one before it (a positive fraction) or after
/// it (a negative one). Measured, Excel 16.0.20527 (env 76a02a5594d8, 2026-11-16, serial
/// one-call layout, B1 holding "x"): `OFFSET(B1,1,0,1E-300,1)` is B1:B2 ("x"),
/// `OFFSET(B1,1,0,1,0.92)` and `OFFSET(B1,1,0,1,-0.5)` are two columns wide (#SPILL! in A1),
/// `OFFSET(B1,1,0,1.9,1)` is B2 and `OFFSET(B1,1,0,1,0)` is #REF!.
fn span(start: i64, size: i64, negative: bool) -> (i64, i64) {
    let far = if negative { start + size + 1 } else { start + size - 1 };
    (start.min(far), start.max(far))
}

/// TRIMRANGE(range, [trim_rows], [trim_cols]) (dc-h9u): the reference to `range` without its
/// leading and trailing blank rows and columns. Each trim argument is 0 (none), 1 (leading), 2
/// (trailing) or 3 (both, the default); any other, a fraction included, is #VALUE! (sweep280 lookup
/// r9 Q1: trim_rows 1.5 and 2.9999999 are #VALUE!). A blank cell is one
/// with no value (empty text is a value). A range of one column and several rows is not trimmed
/// by columns, one of one row and several columns not by rows ([`across_vectors`]); a range trimmed
/// to nothing is #REF!. The trim references
/// `A1:.B9` (trailing), `A1.:B9` (leading) and `A1.:.B9` (both) call it with both arguments the
/// same (calc-fml).
fn trimrange(
    arguments: &[CalcValue],
    services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    let site = Site::new(TRIMRANGE, services);
    let step = (|| {
        // A range left out, or a blank value, is #VALUE! before anything else is read (Excel
        // 16.0.20625, lookup r12 A14 and B-trim: `=TRIMRANGE(,0,0)`, `=TRIMRANGE(,1/0)` and
        // `=TRIMRANGE(IFERROR(Z1,1),0,0)` over a blank Z1 are #VALUE!).
        if matches!(arguments[0].core_ref(), CoreRef::Empty | CoreRef::Missing) {
            return Err(Exit::Error(WorksheetErrorCode::Value));
        }
        site.scalar_operands(&arguments[1..])?;
        // An error given as the range is the result; a function value is a value like a number,
        // read after the modes (Excel 16.0.20625, lookup r12 A14: `=TRIMRANGE(LAMBDA(x,x),1/0)` is
        // #DIV/0!, `..,99)` #VALUE!, `=TRIMRANGE(LAMBDA(x,x))` #CALC!, the function shown).
        super::kit::scalar_error(&arguments[0])?;
        // Both arguments are coerced (left to right: an error returns, text is #VALUE!) before
        // either is checked: only 0 to 3 exactly is a mode, 2.9 is #VALUE! (Excel 16.0.20625).
        let read = |index: usize| -> Step<Option<f64>> {
            match arguments.get(index) {
                None => Ok(None),
                Some(value) if value.is_missing() => Ok(None),
                Some(value) => site.whole_number_argument(index, value).map(Some),
            }
        };
        let (rows, cols) = (read(1)?, read(2)?);
        let mode = |read: Option<f64>| -> Step<u8> {
            match read {
                None => Ok(3),
                Some(n) if (0.0..=3.0).contains(&n) && n.fract() == 0.0 => Ok(n as u8),
                Some(_) => Err(Exit::Error(WorksheetErrorCode::Value)),
            }
        };
        let (rows, cols) = (mode(rows)?, mode(cols)?);
        // The retained unswept scalar controls keep their number, text or logical value.
        if arguments[0].callable_value().is_some()
            || matches!(arguments[0].core_ref(), CoreRef::Number(_) | CoreRef::Text(_) | CoreRef::Logical(_))
        {
            return Ok(Err(Ok(arguments[0].clone())));
        }
        if let CoreRef::Array(array) = arguments[0].core_ref() {
            return Ok(Err(trim_array(array, rows, cols)));
        }
        let Some(reference) = arguments[0].as_reference() else {
            return Err(Exit::Error(WorksheetErrorCode::Value));
        };
        let [area] = reference.areas() else {
            return Err(Exit::Error(WorksheetErrorCode::Value));
        };
        Ok(Ok((*area, rows, cols)))
    })();
    let (area, rows, cols) = match step {
        Ok(Ok(found)) => found,
        Ok(Err(trimmed)) => return Site::finish(trimmed),
        Err(exit) => return Site::finish(Err(exit)),
    };
    let (rows, cols) = across_vectors(area.row_count() as usize, area.column_count() as usize, rows, cols);
    // The rows and columns of the cells that hold a value.
    let mut bounds: Option<(u32, u32, u32, u32)> = None;
    let read = match services.cells() {
        Some(cells) => cells.read_area(area, &mut |key, value| {
            if !matches!(value.core_ref(), CoreRef::Empty | CoreRef::Missing) {
                let (r, c) = (key.row(), key.column());
                bounds = Some(match bounds {
                    None => (r, r, c, c),
                    Some((t, b, l, rt)) => (t.min(r), b.max(r), l.min(c), rt.max(c)),
                });
            }
            ControlFlow::Continue(())
        }),
        None => Err(crate::call::Unreadable),
    };
    if read.is_err() {
        return Err(FunctionFault::ReferenceUnreadable {
            id: TRIMRANGE,
            index: 0,
        });
    }
    let Some((top, bottom, left, right)) = bounds else {
        // Nothing to trim away: the range itself, held or blank (Excel 16.0.20625).
        if rows == 0 && cols == 0 {
            return Site::finish(Ok(CalcValue::reference(ReferenceLike::area(area))));
        }
        return Site::finish(Err(Exit::Error(WorksheetErrorCode::Ref)));
    };
    let (first, last) = (area.first(), area.last());
    let keep = |mode: u8, low: u32, high: u32, min: u32, max: u32| -> (u32, u32) {
        let lead = matches!(mode, 1 | 3);
        let trail = matches!(mode, 2 | 3);
        (if lead { min } else { low }, if trail { max } else { high })
    };
    let (r0, r1) = keep(rows, first.row(), last.row(), top, bottom);
    let (c0, c1) = keep(cols, first.column(), last.column(), left, right);
    let sheet = area.sheet();
    let corner = |row: u32, column: u32| CellKey::new(sheet, row, column).expect("inside the area");
    let trimmed = GridArea::new(corner(r0, c0), corner(r1, c1)).expect("one sheet");
    Site::finish(Ok(CalcValue::reference(ReferenceLike::area(trimmed))))
}

/// The trim modes that apply to a range or array of `height` rows and `width` columns: a column of
/// several rows is not trimmed by columns, and a row of several columns not by rows; a single
/// cell and a larger area are trimmed both ways; this holds for a range, not an array
/// ([`trim_array`]) (Excel 16.0.20625, sweep280 lookup r12 B-trim and
/// C-trim, 54 shapes and modes: over blank R1:R3 trim_cols 1, 2 or 3 keeps all three rows while
/// trim_rows 1 is #REF!; over blank R5:T5 the other way round; blank R7 and R9:S10 are #REF! under
/// any trim and themselves under none; with a value in the middle the vector is trimmed along it).
fn across_vectors(height: usize, width: usize, rows: u8, cols: u8) -> (u8, u8) {
    match (height, width) {
        (h, 1) if h > 1 => (rows, 0),
        (1, w) if w > 1 => (0, cols),
        _ => (rows, cols),
    }
}

/// TRIMRANGE of an array: its leading and trailing rows and columns with no value left out, as
/// a range's are (Excel 16.0.20527: `ROWS(TRIMRANGE({1,2},1))` is 1). Unlike a range's, a row or
/// column of an array is trimmed across too, and an array with no value left is #CALC!, the empty
/// array (Excel 16.0.20625, sweep280 lookup r12 D-trim: TRIMRANGE of CHOOSEROWS(R1:R3,{1;2;3}) over
/// blank cells, of a blank row, cell and area so taken, is #CALC! under every trim, and itself under
/// none).
fn trim_array(array: &CalcArray, rows: u8, cols: u8) -> Step<CalcValue> {
    let shape = array.shape();
    let held = |r: usize, c: usize| {
        array
            .get(r, c)
            .is_some_and(|v| !matches!(v.core_ref(), CoreRef::Empty | CoreRef::Missing))
    };
    let row_held: Vec<usize> = (0..shape.rows)
        .filter(|&r| (0..shape.cols).any(|c| held(r, c)))
        .collect();
    let col_held: Vec<usize> = (0..shape.cols)
        .filter(|&c| (0..shape.rows).any(|r| held(r, c)))
        .collect();
    let (Some(&top), Some(&bottom), Some(&left), Some(&right)) = (
        row_held.first(),
        row_held.last(),
        col_held.first(),
        col_held.last(),
    ) else {
        if rows == 0 && cols == 0 {
            return Ok(CalcValue::array(array.clone()));
        }
        return Err(Exit::Error(WorksheetErrorCode::Calc));
    };
    let span = |mode: u8, low: usize, high: usize, first: usize, last: usize| {
        (
            if matches!(mode, 1 | 3) { first } else { low },
            if matches!(mode, 2 | 3) { last } else { high },
        )
    };
    let (r0, r1) = span(rows, 0, shape.rows - 1, top, bottom);
    let (c0, c1) = span(cols, 0, shape.cols - 1, left, right);
    let out: Vec<Vec<CalcValue>> = (r0..=r1)
        .map(|r| {
            (c0..=c1)
                .map(|c| array.get(r, c).cloned().unwrap_or_else(CalcValue::empty))
                .collect()
        })
        .collect();
    Ok(CalcValue::array(
        CalcArray::from_rows(out).expect("a rectangular array"),
    ))
}

/// ISOMITTED(argument): TRUE when the argument is omitted, as a LAMBDA parameter its call did not
/// supply is (Excel 16.0, 2026-10-23: `=LAMBDA(x,[y],IF(ISOMITTED(y),x*2,x+y))(5)` is 10 and
/// `=ISOMITTED(1)` FALSE).
fn isomitted(
    arguments: &[CalcValue],
    _services: &mut EvalServices<'_>,
) -> Result<CalcValue, FunctionFault> {
    Ok(CalcValue::logical(arguments[0].is_missing()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::call::{FunctionCallScratch, PreparedArguments};
    use crate::catalogue::catalogue;
    use crate::value::{IdAllocator, NumericMode, SheetId};

    struct Given(Vec<CalcValue>);

    impl PreparedArguments for Given {
        fn count(&self) -> usize {
            self.0.len()
        }

        fn argument(&mut self, index: usize) -> CalcValue {
            self.0[index].clone()
        }
    }

    fn call(id: FunctionId, arguments: Vec<CalcValue>) -> Result<CalcValue, FunctionFault> {
        let mode = NumericMode::Fast;
        crate::call::invoke(
            catalogue().resolve(id).unwrap(),
            &mut Given(arguments),
            &mut EvalServices::new(&mode),
            &mut FunctionCallScratch::new(),
        )
    }

    fn area(sheet: SheetId, a: (u32, u32), b: (u32, u32)) -> CalcValue {
        CalcValue::reference(ReferenceLike::area(
            GridArea::new(
                CellKey::new(sheet, a.0, a.1).unwrap(),
                CellKey::new(sheet, b.0, b.1).unwrap(),
            )
            .unwrap(),
        ))
    }

    /// Excel 16.0.20625: the two trim arguments are coerced left to right (an error returns, text
    /// is #VALUE!) before either is checked against 0..3, so `TRIMRANGE(r,-5,#REF!)` is #REF!.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn trimrange_coerces_both_modes_before_checking_their_range() {
        let range = || {
            CalcValue::array(
                CalcArray::from_rows(vec![vec![CalcValue::number(1.0)], vec![CalcValue::number(2.0)]]).unwrap(),
            )
        };
        let n = CalcValue::number;
        let e = |code| CalcValue::error(code);
        let text = |t: &str| CalcValue::text(crate::value::ExcelText::from_utf16_code_units(t.encode_utf16().collect()));
        let cases = [
            (n(-5.0), e(WorksheetErrorCode::Ref), WorksheetErrorCode::Ref),
            (n(9.0), e(WorksheetErrorCode::Div0), WorksheetErrorCode::Div0),
            (n(1.5), e(WorksheetErrorCode::Num), WorksheetErrorCode::Num),
            (e(WorksheetErrorCode::Ref), n(-5.0), WorksheetErrorCode::Ref),
            (e(WorksheetErrorCode::Ref), e(WorksheetErrorCode::Div0), WorksheetErrorCode::Ref),
            (text("a"), e(WorksheetErrorCode::Ref), WorksheetErrorCode::Value),
            (n(-5.0), text("a"), WorksheetErrorCode::Value),
            (n(9.0), n(-1.0), WorksheetErrorCode::Value),
            (e(WorksheetErrorCode::Ref), text("a"), WorksheetErrorCode::Ref),
        ];
        for (rows, cols, expected) in cases {
            assert_eq!(
                call(TRIMRANGE, vec![range(), rows, cols]),
                Ok(CalcValue::error(expected))
            );
        }
    }

    /// With no trimming asked (both modes 0) an array comes back whole even when it holds no value;
    /// any other mode leaves nothing of a blank array, #CALC!, and a blank value is #VALUE! under
    /// every mode (Excel 16.0.20625, sweep280 lookup r12 D-trim: TRIMRANGE of a blank 2x2 array
    /// CHOOSEROWS(R9:S10,{1;2}) is itself under 0,0 and #CALC! under 0,1, 1,0 and 3,3; B-trim:
    /// `=TRIMRANGE(IFERROR(Z1,1),0,0)` and `=TRIMRANGE(IFERROR(Z1,1))` over a blank Z1 are #VALUE!).
    /// A blank range is trimmed as Touchstone's dc-j9k.719/.720 measured it, itself under 0,0 and
    /// #REF! otherwise (C-trim, kept as lookup-r12-c-trim).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn trimrange_without_trimming_keeps_a_blank_argument() {
        let n = CalcValue::number;
        let blank = || {
            CalcValue::array(
                CalcArray::from_rows(vec![
                    vec![CalcValue::empty(), CalcValue::empty()],
                    vec![CalcValue::empty(), CalcValue::empty()],
                ])
                .unwrap(),
            )
        };
        assert_eq!(call(TRIMRANGE, vec![blank(), n(0.0), n(0.0)]), Ok(blank()));
        for (rows, cols) in [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (3.0, 3.0), (0.0, 2.0)] {
            assert_eq!(
                call(TRIMRANGE, vec![CalcValue::empty(), n(rows), n(cols)]),
                Ok(CalcValue::error(WorksheetErrorCode::Value)),
                "{rows} {cols}"
            );
        }
        for (rows, cols) in [(0.0, 1.0), (1.0, 0.0), (3.0, 3.0), (0.0, 2.0)] {
            assert_eq!(
                call(TRIMRANGE, vec![blank(), n(rows), n(cols)]),
                Ok(CalcValue::error(WorksheetErrorCode::Calc)),
                "{rows} {cols}"
            );
        }
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn offset_shifts_and_resizes() {
        let mut ids: IdAllocator<SheetId> = IdAllocator::new();
        let s = ids.issue().unwrap();
        let n = CalcValue::number;
        let a1 = area(s, (1, 1), (1, 1));
        assert_eq!(
            call(OFFSET, vec![a1.clone(), CalcValue::missing(), n(1.0)]),
            Ok(area(s, (1, 2), (1, 2)))
        );
        assert_eq!(
            call(OFFSET, vec![a1.clone(), CalcValue::empty(), n(0.0)]),
            Ok(a1.clone())
        );
        assert_eq!(
            call(
                OFFSET,
                vec![area(s, (5, 1), (5, 1)), n(0.0), n(0.0), n(-2.0)]
            ),
            Ok(area(s, (4, 1), (5, 1)))
        );
        assert_eq!(
            call(OFFSET, vec![a1.clone(), n(1.9), n(2.0), n(2.0), n(3.0)]),
            Ok(area(s, (2, 3), (3, 5)))
        );
        assert_eq!(
            call(OFFSET, vec![area(s, (1, 1), (2, 2)), n(1.0), n(1.0)]),
            Ok(area(s, (2, 2), (3, 3)))
        );
        for refused in [
            vec![a1.clone(), n(-1.0), n(0.0)],
            vec![a1.clone(), n(0.0), n(0.0), n(0.0)],
        ] {
            assert_eq!(
                call(OFFSET, refused),
                Ok(CalcValue::error(WorksheetErrorCode::Ref))
            );
        }
        assert_eq!(
            call(
                OFFSET,
                vec![a1, CalcValue::error(WorksheetErrorCode::NA), n(0.0)]
            ),
            Ok(CalcValue::error(WorksheetErrorCode::NA))
        );
    }

    /// Excel 20527's independent catalogue controls select the original numeric
    /// and text cells with a zero shift. A relocated one-cell reference is still
    /// usable without knowing its original worksheet address.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn offset_zero_shift_preserves_single_reference_without_position() {
        use crate::call::{CellReader, SubtotalExclusions, Unreadable};

        struct Relocated;
        impl CellReader for Relocated {
            fn reference_positions_known(&self) -> bool { false }
            fn read_area(
                &mut self,
                _: GridArea,
                _: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>,
            ) -> Result<(), Unreadable> { Err(Unreadable) }
            fn subtotal_exclusions(&mut self, _: GridArea) -> Option<SubtotalExclusions> { None }
        }

        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let cell = area(sheet, (4, 7), (4, 7));
        let wide = area(sheet, (4, 7), (4, 8));
        let mode = NumericMode::Fast;
        let n = CalcValue::number;
        let run = |args| {
            crate::call::invoke(
                catalogue().resolve(OFFSET).unwrap(),
                &mut Given(args),
                &mut EvalServices::with_cells(&mode, &mut Relocated),
                &mut FunctionCallScratch::new(),
            )
        };
        assert_eq!(run(vec![cell.clone(), n(0.0), n(0.0)]), Ok(cell.clone()));
        assert_eq!(run(vec![cell.clone(), n(0.5), n(-0.5), n(-1.0), n(1.0)]), Ok(cell.clone()));
        let refusal = Err(FunctionFault::NotImplemented { id: OFFSET, argument: Some(0) });
        assert_eq!(run(vec![cell.clone(), n(1.0), n(0.0)]), refusal);
        assert_eq!(
            run(vec![cell.clone(), n(0.0), n(0.0), n(0.5), CalcValue::error(WorksheetErrorCode::Div0)]),
            Ok(CalcValue::error(WorksheetErrorCode::Div0))
        );
        // An extent of exactly zero is #REF! wherever the reference stands, as with a known
        // position (`OFFSET(B1,1,0,1,0)` is #REF!, Excel 16.0.20527).
        assert_eq!(
            run(vec![cell.clone(), n(0.0), n(0.0), n(0.0), n(1.0)]),
            Ok(CalcValue::error(WorksheetErrorCode::Ref))
        );
        // The least subnormal is zero as Excel tests it (`=ROWS(OFFSET(A2,0,0,C4,1))` #REF!,
        // cfr2 B06-aggregate).
        assert_eq!(
            run(vec![cell.clone(), n(0.0), n(0.0), n(f64::from_bits(1)), n(1.0)]),
            Ok(CalcValue::error(WorksheetErrorCode::Ref))
        );
        // A zero shift keeps a reference of several cells too.
        assert_eq!(run(vec![wide.clone(), n(0.0), n(0.0)]), Ok(wide.clone()));
        assert_eq!(run(vec![wide, n(0.0), n(1.0)]), refusal);
        // A shift as large as the grid leaves it from any cell; one row less does not from row 1.
        let rows = f64::from(MAX_ROWS);
        assert_eq!(
            run(vec![cell.clone(), n(rows), n(0.0)]),
            Ok(CalcValue::error(WorksheetErrorCode::Ref))
        );
        assert_eq!(run(vec![cell.clone(), n(rows - 1.0), n(0.0)]), refusal);
        assert_eq!(
            run(vec![cell, n(0.0), n(0.0), n(rows + 1.0)]),
            Ok(CalcValue::error(WorksheetErrorCode::Ref))
        );
    }

    /// With its column known, a reference shifted along its own row is the cell it reaches, or
    /// #REF! when that leaves the grid, whatever the shift.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn offset_uses_known_column_without_claiming_the_row() {
        use crate::call::{CellReader, SubtotalExclusions, Unreadable};
        struct Columns;
        impl CellReader for Columns {
            fn reference_positions_known(&self) -> bool { false }
            fn reference_columns_known(&self) -> bool { true }
            fn read_area(&mut self, _: GridArea, _: &mut dyn FnMut(CellKey, &CalcValue) -> ControlFlow<()>)
                -> Result<(), Unreadable> { Err(Unreadable) }
            fn subtotal_exclusions(&mut self, _: GridArea) -> Option<SubtotalExclusions> { None }
        }
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let cell = area(sheet, (4, 7), (4, 7));
        let mode = NumericMode::Fast;
        let n = CalcValue::number;
        let run = |args| crate::call::invoke(
            catalogue().resolve(OFFSET).unwrap(), &mut Given(args),
            &mut EvalServices::with_cells(&mode, &mut Columns), &mut FunctionCallScratch::new(),
        );
        assert_eq!(run(vec![cell.clone(), n(0.5), n(2.5)]), Ok(area(sheet, (4, 9), (4, 9))));
        let refusal = Err(FunctionFault::NotImplemented { id: OFFSET, argument: Some(0) });
        assert_eq!(run(vec![cell.clone(), n(1.0), n(2.0)]), refusal);
        assert_eq!(run(vec![cell.clone(), n(0.0), n(2.0), n(2.0)]), refusal);
        assert_eq!(run(vec![cell.clone(), n(0.0), n(-3.0)]), Ok(area(sheet, (4, 4), (4, 4))));
        assert_eq!(run(vec![cell.clone(), n(0.0), n(3.0), n(1.0), n(2.0)]), Ok(area(sheet, (4, 10), (4, 11))));
        for cols in [-7.0, f64::from(MAX_COLUMNS) - 6.0] {
            assert_eq!(run(vec![cell.clone(), n(0.0), n(cols)]), Ok(CalcValue::error(WorksheetErrorCode::Ref)));
        }
        assert_eq!(
            run(vec![cell, n(1.0), n(-7.0)]),
            Ok(CalcValue::error(WorksheetErrorCode::Ref))
        );
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn isomitted_is_true_only_for_an_omitted_argument() {
        assert_eq!(
            call(ISOMITTED, vec![CalcValue::missing()]),
            Ok(CalcValue::logical(true))
        );
        assert_eq!(
            call(ISOMITTED, vec![CalcValue::number(1.0)]),
            Ok(CalcValue::logical(false))
        );
    }
}

#[cfg(test)]
mod declaration_equivalence {
    use crate::{FunctionId, catalogue};

    // Snapshot of the preceding declarations, whose source was unchanged since f0be6d14.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn original_entries_equal_shared_declarations() {
        let mut actual = String::new();
        for member in 1..=3 {
            let t = catalogue()
                .resolve(FunctionId::from_raw((40 << 16) | member))
                .unwrap();
            actual.push_str(&format!(
                "{}\t{}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}\t{:?}\n",
                t.id().raw(),
                t.spelling(),
                t.notation(),
                t.kind(),
                t.availability(),
                t.implementation(),
                t.arity(),
                t.result_form(),
                t.argument_demand(),
                t.traits(),
                t.signature_help()
            ));
        }
        let expected = crate::catalogue::original_declaration_snapshot(include_str!(
            "../../../calc-catalogue/tests/fixtures/offset-before.tsv"
        ));
        assert_eq!(actual, expected.as_ref());
    }
}
