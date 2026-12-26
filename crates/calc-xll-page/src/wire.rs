//! The bytes between the host and `guest.js`, which describes the values.

use calc_value::{
    ArrayShape, CalcArray, CalcValue, CellKey, CoreRef, ExcelText, ReferenceLike, SheetId, WorksheetErrorCode,
};
use calc_xll_values::*;

/// The most values one operand can hold, as in the native host.
const MAX_CELLS: usize = 1_048_576;

#[derive(Default)]
pub struct Out(pub Vec<u8>);

impl Out {
    pub fn u8(&mut self, value: u8) {
        self.0.push(value);
    }
    pub fn u32(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    pub fn i32(&mut self, value: i32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    pub fn number(&mut self, value: f64) {
        self.u8(0);
        self.0.extend_from_slice(&value.to_le_bytes());
    }
    pub fn integer(&mut self, value: i32) {
        self.u8(8);
        self.i32(value);
    }
    pub fn error(&mut self, code: i32) {
        self.u8(4);
        self.i32(code);
    }
    /// Text without a tag.
    pub fn units(&mut self, units: &[u16]) {
        self.u32(units.len() as u32);
        for unit in units {
            self.0.extend_from_slice(&unit.to_le_bytes());
        }
    }
    pub fn name(&mut self, text: &str) {
        self.units(&text.encode_utf16().collect::<Vec<_>>());
    }
    pub fn sheet(&mut self, handle: usize) {
        self.u8(9);
        self.u32(handle as u32);
    }
    /// A reference on the calling cell's own sheet (xltypeSRef).
    pub fn local(&mut self, first: CellKey, last: CellKey) {
        self.u8(10);
        self.corners(first, last);
    }
    fn corners(&mut self, first: CellKey, last: CellKey) {
        for index in [first.row(), last.row(), first.column(), last.column()] {
            self.u32(index - 1);
        }
    }

    pub fn value(&mut self, value: &CalcValue, sheets: &mut SheetMap) -> Result<(), String> {
        if value.callable_value().is_some() {
            return Err("dc-snz.2: an XLL argument cannot be a LAMBDA".into());
        }
        match value.core_ref() {
            CoreRef::Number(n) if n.is_finite() => self.number(n),
            CoreRef::Number(_) => return Err("nonfinite XLL argument".into()),
            CoreRef::Logical(b) => {
                self.u8(1);
                self.u8(u8::from(b));
            }
            CoreRef::Empty => self.u8(2),
            CoreRef::Text(text) => {
                let units = text.utf16_code_units();
                if units.len() > 32767 {
                    return Err("XLL string exceeds 32767 UTF-16 units".into());
                }
                self.u8(3);
                self.units(units);
            }
            CoreRef::Error(code) => self.error(error_number(code).ok_or("dc-snz.2: unsupported XLL worksheet error")?),
            CoreRef::Missing => self.u8(6),
            CoreRef::Array(array) => {
                let shape = array.shape();
                self.u8(5);
                self.u32(shape.rows as u32);
                self.u32(shape.cols as u32);
                for cell in array.iter_row_major() {
                    if cell.as_array().is_some() || cell.as_reference().is_some() {
                        return Err("nested array/reference in XLL array".into());
                    }
                    self.value(cell, sheets)?;
                }
            }
            CoreRef::Reference(reference) => {
                let areas = reference.areas();
                let sheet = areas.first().ok_or("empty XLL reference")?.sheet();
                if areas.iter().any(|area| area.sheet() != sheet) {
                    return Err("dc-snz.2: XLOPER12 cannot hold a 3D reference".into());
                }
                let count = u16::try_from(areas.len()).map_err(|_| "too many reference areas")?;
                self.u8(7);
                self.u32(sheets.encode(sheet) as u32);
                self.u32(u32::from(count));
                for area in areas {
                    self.corners(area.first(), area.last());
                }
            }
        }
        Ok(())
    }
}

/// One operand of an `Excel12` call.
pub struct Operand {
    /// `XL_NUM` and the others.
    pub kind: u32,
    /// The sheet of an `XL_REF`, also when it names no cells.
    pub sheet: Option<SheetId>,
    pub value: Result<CalcValue, String>,
}

pub struct In<'a>(pub &'a [u8]);

impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let (taken, rest) = self.0.split_at_checked(n).ok_or("truncated add-in message")?;
        self.0 = rest;
        Ok(taken)
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N], String> {
        Ok(self.take(N)?.try_into().expect("N bytes were taken"))
    }
    pub fn u8(&mut self) -> Result<u8, String> {
        Ok(self.array::<1>()?[0])
    }
    pub fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.array()?))
    }
    pub fn i32(&mut self) -> Result<i32, String> {
        Ok(i32::from_le_bytes(self.array()?))
    }
    fn corners(&mut self) -> Result<[i32; 4], String> {
        Ok([self.i32()?, self.i32()?, self.i32()?, self.i32()?])
    }

    /// `here` is the sheet an xltypeSRef means. The outer error is a broken message; a value that has no
    /// meaning on a worksheet is the operand's own error.
    pub fn operand(&mut self, sheets: &SheetMap, here: Option<SheetId>) -> Result<Operand, String> {
        let plain = |kind, value| Operand { kind, sheet: None, value: Ok(value) };
        Ok(match self.u8()? {
            0 => {
                let number = f64::from_le_bytes(self.array()?);
                plain(XL_NUM, if number.is_finite() { CalcValue::number(number) } else { CalcValue::error(WorksheetErrorCode::Num) })
            }
            1 => plain(XL_BOOL, CalcValue::logical(self.u8()? != 0)),
            2 => plain(XL_NIL, CalcValue::empty()),
            3 => {
                let count = self.u32()? as usize;
                let units = self.take(count.checked_mul(2).ok_or("truncated add-in message")?)?;
                let units = units.chunks_exact(2).map(|unit| u16::from_le_bytes([unit[0], unit[1]])).collect();
                plain(XL_STR, CalcValue::text(ExcelText::from_utf16_code_units(units)))
            }
            4 => {
                let code = self.i32()?;
                let value = WorksheetErrorCode::all()
                    .into_iter()
                    .find(|error| error_number(*error) == Some(code))
                    .map(CalcValue::error)
                    .ok_or_else(|| format!("dc-snz.2: unknown XLL error {code}"));
                Operand { kind: XL_ERR, sheet: None, value }
            }
            5 => {
                let (rows, cols) = (self.u32()? as usize, self.u32()? as usize);
                let count = rows
                    .checked_mul(cols)
                    .filter(|count| (1..=MAX_CELLS).contains(count))
                    .ok_or("invalid or oversized XLL array")?;
                // Each value takes a byte or more.
                if count > self.0.len() {
                    return Err("truncated add-in message".into());
                }
                let mut cells = Vec::with_capacity(count);
                let mut fault = None;
                for _ in 0..count {
                    if self.0.first() == Some(&5) {
                        return Err("nested XLL array/reference".into());
                    }
                    match self.operand(sheets, here)?.value {
                        Ok(cell) if cell.as_array().is_some() || cell.as_reference().is_some() => {
                            return Err("nested XLL array/reference".into());
                        }
                        Ok(cell) => cells.push(cell),
                        Err(why) => fault = Some(why),
                    }
                }
                let value = match fault {
                    Some(why) => Err(why),
                    None => CalcArray::new(ArrayShape { rows, cols }, cells)
                        .map(CalcValue::array)
                        .ok_or_else(|| "invalid XLL array shape".into()),
                };
                Operand { kind: XL_MULTI, sheet: None, value }
            }
            6 => plain(XL_MISSING, CalcValue::missing()),
            7 => {
                let sheet = sheets.decode(self.u32()? as usize);
                let count = self.u32()?;
                let corners = (0..count).map(|_| self.corners()).collect::<Result<Vec<_>, _>>()?;
                let value = sheet.ok_or_else(|| "unknown XLL sheet identity".to_owned()).and_then(|sheet| {
                    let areas = corners.into_iter().map(|c| rectangle(c, sheet)).collect::<Result<_, _>>()?;
                    Ok(CalcValue::reference(ReferenceLike::from_areas(areas).map_err(|why| why.to_string())?))
                });
                Operand { kind: XL_REF, sheet, value }
            }
            8 => plain(XL_INT, CalcValue::number(f64::from(self.i32()?))),
            9 => {
                let sheet = sheets.decode(self.u32()? as usize);
                Operand { kind: XL_REF, sheet, value: Err("null XLL reference table".into()) }
            }
            10 => {
                let corners = self.corners()?;
                let value = here
                    .ok_or_else(|| "SRef without current sheet".to_owned())
                    .and_then(|sheet| Ok(CalcValue::reference(ReferenceLike::area(rectangle(corners, sheet)?))));
                Operand { kind: XL_SREF, sheet: None, value }
            }
            11 => Operand { kind: XL_SREF, sheet: None, value: Err("an SRef without cells".into()) },
            tag => return Err(format!("unknown add-in value {tag}")),
        })
    }
}
