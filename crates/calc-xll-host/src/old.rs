//! `XLOPER`, the operand of Excel 2003 and before, for functions registered with the types `P` and `R` (dc-injyo). It
//! holds a text of 255 bytes in the code page of the system, 65,535 rows, and references to IV65536 at most. What
//! happens beyond that is as measured in Excel 16.0.20729.

use crate::call::{from_ansi, to_ansi};
use calc_value::{ArrayShape, CalcArray, CalcValue, CoreRef, ExcelText, GridArea, ReferenceLike, SheetId, WorksheetErrorCode};
use calc_xll_abi::*;

const ROWS: u32 = 65_536;
const COLUMNS: u32 = 256;
const TEXT: usize = 255;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    row_first: u16,
    row_last: u16,
    col_first: u8,
    col_last: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Array {
    values: *mut OldOper,
    rows: u16,
    columns: u16,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Reference {
    table: *mut u16,
    sheet: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Single {
    count: u16,
    rectangle: Rect,
}

#[repr(C)]
#[derive(Clone, Copy)]
union Value {
    number: f64,
    string: *mut u8,
    word: u16,
    array: Array,
    reference: Reference,
    single: Single,
    all: [u64; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct OldOper {
    value: Value,
    xltype: u16,
}

impl OldOper {
    fn new(xltype: u32, value: Value) -> Self {
        Self { value, xltype: xltype as u16 }
    }
    fn word(xltype: u32, word: u16) -> Self {
        // The rest of the value is zero, not what the memory held.
        let mut value = Value { all: [0; 2] };
        value.word = word;
        Self::new(xltype, value)
    }
    fn error(error: WorksheetErrorCode) -> Option<Self> {
        error_number(error).map(|number| Self::word(XL_ERR, number as u16))
    }
}

/// The memory of the operands of one call.
#[derive(Default)]
pub(crate) struct Operands {
    opers: Vec<Box<[OldOper]>>,
    texts: Vec<Box<[u8]>>,
    tables: Vec<Box<[u16]>>,
}

impl Operands {
    /// The address of `value` as an `XLOPER`. `here` is the caller's sheet when its name is known, as for `XLOPER12`.
    pub(crate) fn pass(&mut self, value: &CalcValue, sheets: &mut SheetMap, here: Option<SheetId>) -> Result<usize, String> {
        let oper = match self.oper(value, sheets, here)? {
            Some(oper) => oper,
            None => OldOper::error(WorksheetErrorCode::NA).expect("#N/A has a number"),
        };
        let mut held = vec![oper].into_boxed_slice();
        let at = held.as_mut_ptr() as usize;
        self.opers.push(held);
        Ok(at)
    }

    /// `None` for a value that is too large for an `XLOPER`: the add-in gets #N/A for all of it.
    fn oper(&mut self, value: &CalcValue, sheets: &mut SheetMap, here: Option<SheetId>) -> Result<Option<OldOper>, String> {
        if value.callable_value().is_some() {
            return Err("dc-snz.2: an XLL argument cannot be a LAMBDA".into());
        }
        Ok(Some(match value.core_ref() {
            CoreRef::Number(number) if number.is_finite() => OldOper::new(XL_NUM, Value { number }),
            CoreRef::Number(_) => return Err("nonfinite XLL argument".into()),
            CoreRef::Logical(yes) => OldOper::word(XL_BOOL, u16::from(yes)),
            CoreRef::Error(error) => OldOper::error(error).ok_or("dc-snz.2: unsupported XLL worksheet error")?,
            CoreRef::Empty => OldOper::word(XL_NIL, 0),
            CoreRef::Missing => OldOper::word(XL_MISSING, 0),
            CoreRef::Text(text) => {
                let bytes = to_ansi(text.utf16_code_units());
                if bytes.len() > TEXT {
                    return Ok(None);
                }
                // A zero behind the text, for add-ins that read it as a C string.
                let mut held = vec![0u8; bytes.len() + 2].into_boxed_slice();
                held[0] = bytes.len() as u8;
                held[1..=bytes.len()].copy_from_slice(&bytes);
                let string = held.as_mut_ptr();
                self.texts.push(held);
                OldOper::new(XL_STR, Value { string })
            }
            CoreRef::Array(array) => {
                let shape = array.shape();
                if shape.rows > ROWS as usize || shape.cols > usize::from(u16::MAX) {
                    return Ok(None);
                }
                let mut cells = Vec::with_capacity(array.cell_count());
                for row in 0..shape.rows {
                    for col in 0..shape.cols {
                        let cell = array.get(row, col).unwrap();
                        if cell.as_array().is_some() || cell.as_reference().is_some() {
                            return Err("nested array/reference in XLL array".into());
                        }
                        let Some(cell) = self.oper(cell, sheets, here)? else { return Ok(None) };
                        cells.push(cell);
                    }
                }
                let mut cells = cells.into_boxed_slice();
                let values = cells.as_mut_ptr();
                self.opers.push(cells);
                // 65,536 rows are 0 in the 16 bits there are for them, in Excel too.
                OldOper::new(XL_MULTI, Value { array: Array { values, rows: shape.rows as u16, columns: shape.cols as u16 } })
            }
            CoreRef::Reference(reference) => {
                let areas = reference.areas();
                let sheet = areas.first().ok_or("empty XLL reference")?.sheet();
                if areas.iter().any(|area| area.sheet() != sheet) {
                    return Err("dc-snz.2: XLOPER cannot hold a 3D reference".into());
                }
                if areas.iter().any(|area| area.last().row() > ROWS || area.last().column() > COLUMNS) {
                    return Ok(OldOper::error(WorksheetErrorCode::Ref));
                }
                let rects = areas.iter().map(|area| Rect {
                    row_first: (area.first().row() - 1) as u16,
                    row_last: (area.last().row() - 1) as u16,
                    col_first: (area.first().column() - 1) as u8,
                    col_last: (area.last().column() - 1) as u8,
                });
                if areas.len() == 1 && here == Some(sheet) {
                    let mut value = Value { all: [0; 2] };
                    // Excel leaves the count at 0 here.
                    value.single = Single { count: 0, rectangle: rects.last().unwrap_or_default() };
                    return Ok(Some(OldOper::new(XL_SREF, value)));
                }
                let mut table = vec![u16::try_from(areas.len()).map_err(|_| "too many reference areas")?];
                for rect in rects {
                    table.extend([rect.row_first, rect.row_last, u16::from_ne_bytes([rect.col_first, rect.col_last])]);
                }
                let mut table = table.into_boxed_slice();
                let at = table.as_mut_ptr();
                self.tables.push(table);
                OldOper::new(XL_REF, Value { reference: Reference { table: at, sheet: sheets.encode(sheet) } })
            }
        }))
    }
}

/// The type word of an `XLOPER`, with its ownership bits.
/// # Safety
/// `at` must point to an `XLOPER`.
pub(crate) unsafe fn flags(at: usize) -> u32 {
    u32::from(unsafe { std::ptr::addr_of!((*(at as *const OldOper)).xltype).read_unaligned() })
}

/// Copy an `XLOPER` that an add-in made. A null pointer is #NUM!, as for `XLOPER12`.
/// # Safety
/// All its pointers and lengths must be valid for reading.
pub(crate) unsafe fn read(at: usize, sheets: &SheetMap, here: Option<SheetId>) -> Result<CalcValue, String> {
    unsafe { copy(at as *const OldOper, sheets, here, false) }
}

unsafe fn copy(at: *const OldOper, sheets: &SheetMap, here: Option<SheetId>, inside: bool) -> Result<CalcValue, String> {
    let num = || CalcValue::error(WorksheetErrorCode::Num);
    if at.is_null() {
        return Ok(num());
    }
    let oper = unsafe { at.read_unaligned() };
    let area = |rect: Rect, sheet| {
        let [row_first, row_last] = [rect.row_first, rect.row_last].map(i32::from);
        let [col_first, col_last] = [rect.col_first, rect.col_last].map(i32::from);
        rectangle([row_first, row_last, col_first, col_last], sheet)
    };
    let refer = |areas: Vec<GridArea>| ReferenceLike::from_areas(areas).map(CalcValue::reference).map_err(|why| why.to_string());
    Ok(match u32::from(oper.xltype) & TYPE_MASK {
        XL_NUM => {
            let number = unsafe { oper.value.number };
            if number.is_finite() { CalcValue::number(number) } else { num() }
        }
        XL_INT => CalcValue::number(f64::from(unsafe { oper.value.word } as i16)),
        XL_BOOL => CalcValue::logical(unsafe { oper.value.word } != 0),
        XL_NIL => CalcValue::empty(),
        XL_MISSING => CalcValue::missing(),
        XL_ERR => {
            let number = i32::from(unsafe { oper.value.word });
            let error = WorksheetErrorCode::all().into_iter().find(|error| error_number(*error) == Some(number));
            CalcValue::error(error.unwrap_or(WorksheetErrorCode::Num))
        }
        XL_STR => {
            let text = unsafe { oper.value.string };
            if text.is_null() {
                return Err("null XLL string".into());
            }
            let bytes = unsafe { std::slice::from_raw_parts(text.add(1), usize::from(text.read())) };
            CalcValue::text(ExcelText::from_utf16_code_units(from_ansi(bytes)))
        }
        XL_MULTI | XL_REF | XL_SREF if inside => return Err("nested XLL array/reference".into()),
        XL_MULTI => {
            let Array { values, rows, columns } = unsafe { oper.value.array };
            let shape = ArrayShape { rows: rows.into(), cols: columns.into() };
            let count = shape.rows * shape.cols;
            if values.is_null() || count == 0 || count > 1_048_576 {
                return Err("null, empty or oversized XLL array".into());
            }
            let cells = (0..count).map(|index| unsafe { copy(values.wrapping_add(index), sheets, here, true) });
            CalcValue::array(CalcArray::new(shape, cells.collect::<Result<_, _>>()?).ok_or("invalid XLL array shape")?)
        }
        XL_SREF => {
            let rect = unsafe { oper.value.single }.rectangle;
            refer(vec![area(rect, here.ok_or("SRef without current sheet")?)?])?
        }
        XL_REF => {
            let Reference { table, sheet } = unsafe { oper.value.reference };
            let sheet = sheets.decode(sheet).ok_or("unknown XLL sheet identity")?;
            if table.is_null() {
                return Err("null XLL reference table".into());
            }
            let count = usize::from(unsafe { table.read_unaligned() });
            let rects = table.wrapping_add(1).cast::<Rect>();
            refer((0..count).map(|index| area(unsafe { rects.wrapping_add(index).read_unaligned() }, sheet)).collect::<Result<_, _>>()?)?
        }
        // Excel gives #NUM! for a type that it doesn't take.
        _ => num(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use calc_value::{CellKey, IdAllocator};

    /// Native-only: the layout is that of the C header on a 64-bit system.
    #[test]
    fn the_layout_is_that_of_the_header() {
        assert_eq!((std::mem::size_of::<OldOper>(), std::mem::offset_of!(OldOper, xltype)), (24, 16));
        assert_eq!((std::mem::size_of::<Rect>(), std::mem::offset_of!(Single, rectangle)), (6, 2));
        assert_eq!((std::mem::offset_of!(Array, rows), std::mem::offset_of!(Array, columns)), (8, 10));
        assert_eq!(std::mem::offset_of!(Reference, sheet), 8);
    }

    /// Native-only: a value an `XLOPER` can hold comes back as it was, and one it can't is Excel's error.
    #[test]
    fn values_cross_and_large_ones_are_errors() {
        let sheet = IdAllocator::<SheetId>::new().issue().unwrap();
        let mut sheets = SheetMap::default();
        let text = |text: &str| CalcValue::text(ExcelText::from_interop_assignment(text));
        let cell = |row, column| GridArea::cell(CellKey::new(sheet, row, column).unwrap());
        let refer = |areas| CalcValue::reference(ReferenceLike::from_areas(areas).unwrap());
        let tall = |rows| CalcValue::array(CalcArray::new(ArrayShape { rows, cols: 1 }, vec![CalcValue::empty(); rows]).unwrap());
        let row = |cells| CalcValue::array(CalcArray::from_rows(vec![cells]).unwrap());
        let (na, bad) = (CalcValue::error(WorksheetErrorCode::NA), CalcValue::error(WorksheetErrorCode::Ref));
        let same = [
            CalcValue::number(1.5), CalcValue::logical(true), CalcValue::empty(), CalcValue::missing(), text(""), text("caf\u{e9}"),
            text(&"M".repeat(255)), na.clone(), row(vec![CalcValue::number(1.), text("x"), bad.clone()]), refer(vec![cell(65_536, 256)]),
            refer(vec![cell(1, 1), cell(3, 2)]), tall(65_535),
        ];
        let changed = [
            (text(&"N".repeat(256)), na.clone()), (row(vec![CalcValue::number(1.), text(&"N".repeat(300))]), na.clone()),
            (tall(65_537), na), (refer(vec![cell(65_537, 1)]), bad.clone()), (refer(vec![cell(1, 1), cell(1, 257)]), bad),
        ];
        for (value, wanted) in same.into_iter().map(|own| (own.clone(), own)).chain(changed) {
            for here in [Some(sheet), None] {
                let mut memory = Operands::default();
                let at = memory.pass(&value, &mut sheets, here).unwrap();
                assert_eq!(unsafe { read(at, &sheets, Some(sheet)) }, Ok(wanted.clone()));
            }
        }
        assert_eq!(unsafe { read(0, &sheets, None) }, Ok(CalcValue::error(WorksheetErrorCode::Num)));
    }
}
