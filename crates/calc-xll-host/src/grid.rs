//! Arrays of numbers, for the types `K`, `K%`, `O` and `O%` (dc-17spk.18). What becomes a number, and what keeps the
//! function from being called, is as measured in Excel 16.0.20729.

use calc_value::{ArrayShape, CalcArray, CalcValue, CoreRef, WorksheetErrorCode};
use calc_xll_abi::{XL_NUM, XllType, coerce};

/// The most cells a function may return.
const CELLS: usize = 1_048_576;

pub(crate) fn takes(kind: XllType) -> bool {
    matches!(kind, XllType::Fp | XllType::Fp12 | XllType::Array | XllType::Array12)
}
/// How many parameters of the C function one argument of this type is.
pub(crate) fn width(kind: XllType) -> usize {
    if matches!(kind, XllType::Array | XllType::Array12) { 3 } else { 1 }
}

/// `value` as an array of numbers; an empty cell is 0. `None` when the function isn't called and its cell is #VALUE!.
pub(crate) fn numbers(value: &CalcValue) -> Result<Option<CalcValue>, String> {
    let number = |cell: &CalcValue| match cell.core_ref() {
        CoreRef::Number(_) => Ok(Some(cell.clone())),
        CoreRef::Text(_) | CoreRef::Logical(_) | CoreRef::Empty => match coerce(cell.clone(), XL_NUM) {
            Ok(number) => Ok(Some(number)),
            Err((_, why)) if why.contains("dc-snz.") => Err(why),
            Err(_) => Ok(None),
        },
        _ => Ok(None),
    };
    let Some(array) = value.as_array() else {
        return Ok(number(value)?.map(|number| CalcValue::array(CalcArray::from_scalar(number))));
    };
    let shape = array.shape();
    let mut cells = Vec::with_capacity(array.cell_count());
    for at in 0..shape.rows * shape.cols {
        match number(array.get(at / shape.cols, at % shape.cols).ok_or("a hole in an array")?)? {
            Some(number) => cells.push(number),
            None => return Ok(None),
        }
    }
    Ok(CalcArray::new(shape, cells).map(CalcValue::array))
}

/// The memory of the arrays of one call.
#[derive(Default)]
pub(crate) struct Grids {
    /// The two sizes, and then the numbers.
    held: Vec<Box<[f64]>>,
}
impl Grids {
    /// The addresses that a function gets for what [`numbers`] made: one, or three for the types `O` and `O%`.
    pub(crate) fn pass(&mut self, kind: XllType, value: &CalcValue) -> Result<Vec<u64>, String> {
        let array = value.as_array().ok_or("an array type needs an array")?;
        let shape = array.shape();
        // The old types have 16 bits for a size and keep the low ones: Excel passes 65,537 rows as 1.
        let sizes = if matches!(kind, XllType::Fp | XllType::Array) {
            shape.rows as u64 & 0xffff | (shape.cols as u64 & 0xffff) << 16
        } else {
            shape.rows as u64 & 0xffff_ffff | (shape.cols as u64) << 32
        };
        let mut held = Vec::with_capacity(array.cell_count() + 1);
        held.push(f64::from_bits(sizes));
        for at in 0..shape.rows * shape.cols {
            let cell = array.get(at / shape.cols, at % shape.cols).and_then(CalcValue::as_number);
            held.push(cell.ok_or("an array type needs numbers")?);
        }
        let mut held = held.into_boxed_slice();
        let at = held.as_mut_ptr() as u64;
        self.held.push(held);
        Ok(match kind {
            XllType::Array => vec![at, at + 2, at + 8],
            XllType::Array12 => vec![at, at + 4, at + 8],
            _ => vec![at],
        })
    }
}

/// Copy an array of numbers that a function returned or changed; a number that isn't finite is #NUM!.
/// # Safety
/// The addresses must be those of an array of this type.
pub(crate) unsafe fn read(kind: XllType, at: &[u64]) -> Result<CalcValue, String> {
    let at = at.iter().map(|at| *at as usize).collect::<Vec<_>>();
    let short = |at: usize| i32::from(unsafe { (at as *const u16).read_unaligned() });
    let long = |at: usize| unsafe { (at as *const i32).read_unaligned() };
    let (rows, columns, cells) = match (kind, at.as_slice()) {
        (XllType::Fp, [at]) => (short(*at), short(at + 2), at + 8),
        (XllType::Fp12, [at]) => (long(*at), long(at + 4), at + 8),
        (XllType::Array, [rows, columns, cells]) => (short(*rows), short(*columns), *cells),
        (XllType::Array12, [rows, columns, cells]) => (long(*rows), long(*columns), *cells),
        _ => return Err(format!("dc-snz.2: return ABI {kind:?} not modelled")),
    };
    let size = |size| usize::try_from(size).map_err(|_| "a negative size of an XLL array");
    let shape = ArrayShape { rows: size(rows)?, cols: size(columns)? };
    let count = shape.rows.checked_mul(shape.cols).filter(|count| (1..=CELLS).contains(count));
    let cells = (0..count.ok_or("an empty or oversized XLL array")?).map(|index| {
        let number = unsafe { (cells as *const f64).add(index).read_unaligned() };
        if number.is_finite() { CalcValue::number(number) } else { CalcValue::error(WorksheetErrorCode::Num) }
    });
    CalcArray::new(shape, cells.collect()).map(CalcValue::array).ok_or("invalid XLL array shape".into())
}
