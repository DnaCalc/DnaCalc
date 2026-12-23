//! Values across the C boundary: 16 bytes each. DNA Calc holds text as Excel does, in UTF-16 code units. It crosses as
//! those units (TEXT16) or as UTF-8 (TEXT), where an unpaired surrogate has the three bytes UTF-8 would give it. Either
//! way text goes out and comes back unchanged.

use calc_value::{ArrayShape, CalcArray, CalcValue, CoreRef, ExcelText, WorksheetErrorCode};

pub const EMPTY: u16 = 0;
pub const NUMBER: u16 = 1;
pub const TEXT: u16 = 2;
pub const BOOL: u16 = 3;
pub const ERROR: u16 = 4;
pub const ARRAY: u16 = 5;
pub const MISSING: u16 = 6;
pub const DATE: u16 = 8;
pub const RANGE: u16 = 11;
pub const TEXT16: u16 = 12;

thread_local! {
    /// Whether the engine at work answers UTF-16: texts as TEXT16, and places in code units.
    pub static UTF16: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Excel's numbers of its worksheet errors.
const ERRORS: [(i64, WorksheetErrorCode); 14] = [
    (2000, WorksheetErrorCode::Null),
    (2007, WorksheetErrorCode::Div0),
    (2015, WorksheetErrorCode::Value),
    (2023, WorksheetErrorCode::Ref),
    (2029, WorksheetErrorCode::Name),
    (2036, WorksheetErrorCode::Num),
    (2042, WorksheetErrorCode::NA),
    (2043, WorksheetErrorCode::GettingData),
    (2045, WorksheetErrorCode::Spill),
    (2046, WorksheetErrorCode::Connect),
    (2047, WorksheetErrorCode::Blocked),
    (2049, WorksheetErrorCode::Field),
    (2050, WorksheetErrorCode::Calc),
    (2051, WorksheetErrorCode::Busy),
];

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Value {
    pub kind: u16,
    pub state: u16,
    pub length: u32,
    pub payload: Payload,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union Payload {
    pub number: f64,
    pub integer: i64,
    pub text: *const u8,
    pub text16: *const u16,
    pub array: *const Table,
    pub object: u64,
}

const _: () = assert!(size_of::<Value>() == 16);

/// `dna_table` in its first three fields, and what it points to.
#[repr(C)]
pub struct Table {
    pub rows: u32,
    pub columns: u32,
    pub cells: *const Value,
    held: Vec<Value>,
    text: Vec<u8>,
    text16: Vec<u16>,
    arrays: Vec<Box<Table>>,
}

/// A table being made. Text and arrays move while it grows, so a cell holds their place until the end.
#[derive(Default)]
pub struct Builder {
    cells: Vec<Value>,
    text: Vec<u8>,
    text16: Vec<u16>,
    arrays: Vec<Box<Table>>,
}

impl Builder {
    pub fn add(&mut self, kind: u16, state: u16, payload: Payload) {
        self.cells.push(Value {
            kind,
            state,
            length: 0,
            payload,
        });
    }

    pub fn number(&mut self, number: impl Into<f64>) {
        self.add(
            NUMBER,
            0,
            Payload {
                number: number.into(),
            },
        );
    }

    pub fn logical(&mut self, value: bool) {
        self.add(
            BOOL,
            0,
            Payload {
                integer: value.into(),
            },
        );
    }

    pub fn text(&mut self, text: &str) {
        self.units(&text.encode_utf16().collect::<Vec<_>>(), 0);
    }

    pub fn units(&mut self, units: &[u16], state: u16) {
        if UTF16.get() {
            let start = self.text16.len() as i64;
            self.text16.extend_from_slice(units);
            self.text16.push(0);
            self.cells.push(Value {
                kind: TEXT16,
                state,
                length: units.len() as u32,
                payload: Payload { integer: start },
            });
            return;
        }
        let start = self.text.len();
        encode(units, &mut self.text);
        let length = (self.text.len() - start) as u32;
        self.text.push(0);
        self.cells.push(Value {
            kind: TEXT,
            state,
            length,
            payload: Payload {
                integer: start as i64,
            },
        });
    }

    pub fn array(&mut self, inner: Table, state: u16) {
        self.arrays.push(Box::new(inner));
        self.add(
            ARRAY,
            state,
            Payload {
                integer: self.arrays.len() as i64 - 1,
            },
        );
    }

    pub fn push(&mut self, value: &CalcValue, state: u16) -> Result<(), String> {
        let integer = |integer: i64| Payload { integer };
        match value.core_ref() {
            CoreRef::Empty => self.add(EMPTY, state, integer(0)),
            CoreRef::Missing => self.add(MISSING, state, integer(0)),
            CoreRef::Number(number) => self.add(NUMBER, state, Payload { number }),
            CoreRef::Logical(value) => self.add(BOOL, state, integer(value.into())),
            CoreRef::Text(text) => self.units(text.utf16_code_units(), state),
            CoreRef::Error(code) => {
                let number = ERRORS
                    .iter()
                    .find(|(_, other)| *other == code)
                    .map(|(number, _)| *number);
                self.add(
                    ERROR,
                    state,
                    integer(number.ok_or("an error without a number")?),
                );
            }
            CoreRef::Array(array) => {
                let inner = Self::of_array(array, state)?;
                self.array(inner, state);
            }
            _ => return Err("this answer has no value".into()),
        }
        Ok(())
    }

    fn of_array(array: &CalcArray, state: u16) -> Result<Table, String> {
        let mut made = Builder::default();
        for cell in array.iter_row_major() {
            made.push(cell, state)?;
        }
        Ok(made.table(array.shape().rows as u32, array.shape().cols as u32))
    }

    /// One answer: an array as a table of its own shape, anything else as one cell.
    pub fn of(value: &CalcValue) -> Result<Table, String> {
        if let Some(array) = value.as_array() {
            return Self::of_array(array, 0);
        }
        let mut made = Builder::default();
        made.push(value, 0)?;
        Ok(made.table(1, 1))
    }

    /// A list with `columns` cells in each row.
    pub fn list(self, columns: u32) -> Table {
        let rows = self.cells.len() as u32 / columns;
        self.table(rows, columns)
    }

    pub fn table(mut self, rows: u32, columns: u32) -> Table {
        for cell in &mut self.cells {
            // SAFETY: a cell of these kinds was given a place in `text` or `arrays`.
            unsafe {
                match cell.kind {
                    TEXT => {
                        cell.payload.text = self.text.as_ptr().add(cell.payload.integer as usize)
                    }
                    TEXT16 => {
                        cell.payload.text16 =
                            self.text16.as_ptr().add(cell.payload.integer as usize)
                    }
                    ARRAY => {
                        cell.payload.array = &raw const *self.arrays[cell.payload.integer as usize]
                    }
                    _ => {}
                }
            }
        }
        Table {
            rows,
            columns,
            cells: self.cells.as_ptr(),
            held: self.cells,
            text: self.text,
            text16: self.text16,
            arrays: self.arrays,
        }
    }
}

impl Value {
    /// The text of a TEXT or TEXT16 value.
    ///
    /// # Safety
    /// The text the caller's value names is there for the length of the call.
    pub unsafe fn excel_text(&self) -> Result<ExcelText, String> {
        if self.length == 0 {
            return Ok(ExcelText::from_utf16_code_units(Vec::new()));
        }
        if unsafe { self.payload.text }.is_null() {
            return Err("a text is null".into());
        }
        if self.kind == TEXT16 {
            return Ok(ExcelText::from_utf16_code_units(
                unsafe { std::slice::from_raw_parts(self.payload.text16, self.length as usize) }
                    .to_vec(),
            ));
        }
        decode(unsafe { std::slice::from_raw_parts(self.payload.text, self.length as usize) })
    }

    /// The table of an ARRAY or RANGE value.
    ///
    /// # Safety
    /// The table and its cells are there for the length of the call.
    pub unsafe fn table<'a>(&self) -> Result<(&'a Table, &'a [Value]), String> {
        let table = unsafe { self.payload.array.as_ref() }.ok_or("an array is null")?;
        if table.cells.is_null() || table.rows == 0 || table.columns == 0 {
            return Err("an array has no cells".into());
        }
        Ok((table, unsafe {
            std::slice::from_raw_parts(table.cells, table.rows as usize * table.columns as usize)
        }))
    }

    /// # Safety
    /// What the caller's value names is there for the length of the call.
    pub unsafe fn calc(&self) -> Result<CalcValue, String> {
        unsafe {
            Ok(match self.kind {
                EMPTY => CalcValue::empty(),
                MISSING => CalcValue::missing(),
                NUMBER | DATE if self.payload.number.is_finite() => {
                    CalcValue::number(self.payload.number)
                }
                NUMBER | DATE => {
                    return Err("Excel has no number that is infinite or not a number".into());
                }
                BOOL => CalcValue::logical(self.payload.integer != 0),
                TEXT | TEXT16 => CalcValue::text(self.excel_text()?),
                ERROR => {
                    let number = self.payload.integer;
                    let code = ERRORS
                        .iter()
                        .find(|(other, _)| *other == number)
                        .map(|(_, code)| *code);
                    CalcValue::error(code.ok_or_else(|| format!("{number} is no Excel error"))?)
                }
                ARRAY => {
                    let (table, cells) = self.table()?;
                    let shape = ArrayShape {
                        rows: table.rows as usize,
                        cols: table.columns as usize,
                    };
                    let cells = cells
                        .iter()
                        .map(|cell| cell.cell())
                        .collect::<Result<Vec<_>, _>>()?;
                    CalcValue::array(
                        CalcArray::new(shape, cells).expect("the cells fill the shape"),
                    )
                }
                kind => return Err(format!("a value of kind {kind} cannot be used here")),
            })
        }
    }

    /// # Safety
    /// As for [`Value::calc`].
    pub unsafe fn cell(&self) -> Result<CalcValue, String> {
        if self.kind == ARRAY {
            Err("an array inside an array".into())
        } else {
            unsafe { self.calc() }
        }
    }
}

fn encode(units: &[u16], out: &mut Vec<u8>) {
    for unit in char::decode_utf16(units.iter().copied()) {
        match unit {
            Ok(character) => out.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes()),
            Err(alone) => {
                let unit = alone.unpaired_surrogate();
                out.extend([
                    0xE0 | (unit >> 12) as u8,
                    0x80 | (unit >> 6 & 0x3F) as u8,
                    0x80 | (unit & 0x3F) as u8,
                ]);
            }
        }
    }
}

fn decode(bytes: &[u8]) -> Result<ExcelText, String> {
    let mut units = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    loop {
        let good = match std::str::from_utf8(rest) {
            Ok(text) => {
                units.extend(text.encode_utf16());
                return Ok(ExcelText::from_utf16_code_units(units));
            }
            Err(stop) => stop.valid_up_to(),
        };
        units.extend(
            std::str::from_utf8(&rest[..good])
                .expect("it was just checked")
                .encode_utf16(),
        );
        match rest[good..] {
            [0xED, second @ 0xA0..=0xBF, third @ 0x80..=0xBF, ..] => {
                units.push(0xD000 | u16::from(second & 0x3F) << 6 | u16::from(third & 0x3F));
                rest = &rest[good + 3..];
            }
            _ => return Err("a text is not UTF-8".into()),
        }
    }
}
