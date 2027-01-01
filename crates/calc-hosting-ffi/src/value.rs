//! Values of Excel's object model across the C boundary, beside the worksheet values that all three libraries have.

use calc_object_model::{AutoArray, AutoValue, ObjectRef};
use dnacalc_functions::value::{
    ARRAY, BOOL, Builder, DATE, EMPTY, ERROR, MISSING, NUMBER, Payload, TEXT, Table, Value,
};

pub const ENTERED: u16 = 0;
pub const CALCULATED: u16 = 1;
pub const FROM_FILE: u16 = 2;
pub const OUT_OF_DATE: u16 = 3;
pub use dnacalc_functions::value::UNSUPPORTED;

const INTEGER: u16 = 7;
const CURRENCY: u16 = 9;
const OBJECT: u16 = 10;

fn push(
    to: &mut Builder,
    value: AutoValue,
    hold: &mut dyn FnMut(ObjectRef) -> u64,
) -> Result<(), String> {
    let integer = |integer: i64| Payload { integer };
    let number = |number: f64| Payload { number };
    match value {
        AutoValue::Empty | AutoValue::Null => to.add(EMPTY, 0, integer(0)),
        AutoValue::Missing => to.add(MISSING, 0, integer(0)),
        AutoValue::Bool(value) => to.logical(value),
        AutoValue::I2(value) => to.add(INTEGER, 0, integer(value.into())),
        AutoValue::I4(value) => to.add(INTEGER, 0, integer(value.into())),
        AutoValue::R4(value) => to.number(value),
        AutoValue::R8(value) => to.number(value),
        AutoValue::Currency(value) => to.add(CURRENCY, 0, integer(value)),
        AutoValue::Date(value) => to.add(DATE, 0, number(value)),
        AutoValue::Error(value) => to.add(ERROR, 0, integer(value.into())),
        AutoValue::Text(text) => to.units(text.utf16_code_units(), 0),
        AutoValue::Object(object) => to.add(
            OBJECT,
            0,
            Payload {
                object: hold(object),
            },
        ),
        AutoValue::Array(array) => {
            let inner = cells(*array, hold)?;
            to.array(inner, 0);
        }
        other => {
            return Err(format!(
                "this value cannot be given to a program: {other:?}"
            ));
        }
    }
    Ok(())
}

fn cells(array: AutoArray, hold: &mut dyn FnMut(ObjectRef) -> u64) -> Result<Table, String> {
    let (rows, columns) = array.grid_size();
    let mut made = Builder::default();
    for value in array.values {
        push(&mut made, value, hold)?;
    }
    Ok(made.table(rows, columns))
}

/// One answer of the object model: an array as a table of its own, anything else as one cell.
pub fn table_of(value: AutoValue, hold: &mut dyn FnMut(ObjectRef) -> u64) -> Result<Table, String> {
    if let AutoValue::Array(array) = value {
        return cells(*array, hold);
    }
    let mut made = Builder::default();
    push(&mut made, value, hold)?;
    Ok(made.table(1, 1))
}

/// # Safety
/// The text or array the caller's value names is there for the length of the call.
pub unsafe fn auto(value: &Value, object: &dyn Fn(u64) -> Option<ObjectRef>) -> Result<AutoValue, String> {
    unsafe { auto_in(value, object, 16) }
}

/// A table can name itself, so `room` says how many may still stand in one another.
unsafe fn auto_in(
    value: &Value,
    object: &dyn Fn(u64) -> Option<ObjectRef>,
    room: usize,
) -> Result<AutoValue, String> {
    unsafe {
        Ok(match value.kind {
            EMPTY if value.state == UNSUPPORTED => return Err("a cell that DNA Calc could not calculate has no value to pass on".into()),
            EMPTY => AutoValue::Empty,
            MISSING => AutoValue::Missing,
            NUMBER => AutoValue::R8(value.payload.number),
            BOOL => AutoValue::Bool(value.payload.integer != 0),
            ERROR => AutoValue::Error(value.payload.integer.try_into().map_err(|_| "there is no such error")?),
            INTEGER => AutoValue::I4(
                value
                    .payload
                    .integer
                    .try_into()
                    .map_err(|_| "a whole number is too large")?,
            ),
            DATE => AutoValue::Date(value.payload.number),
            CURRENCY => AutoValue::Currency(value.payload.integer),
            TEXT => AutoValue::Text(value.excel_text()?),
            OBJECT => {
                AutoValue::Object(object(value.payload.object).ok_or("an object was released")?)
            }
            ARRAY => {
                let room = room.checked_sub(1).ok_or("the arrays stand too deep in one another")?;
                let (table, cells) = value.table()?;
                let cells = cells
                    .iter()
                    .map(|cell| auto_in(cell, object, room))
                    .collect::<Result<Vec<_>, _>>()?;
                AutoValue::Array(Box::new(AutoArray::matrix(
                    table.rows,
                    table.columns,
                    (1, 1),
                    cells,
                )))
            }
            kind => return Err(format!("a value of kind {kind} cannot be used here")),
        })
    }
}
