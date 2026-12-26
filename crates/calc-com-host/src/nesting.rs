//! How deep a client's value may hold others: arrays in arrays, and variants that name variants, themselves perhaps.
use calc_object_model::AutoError;
use std::cell::Cell;

const DEEPEST: u32 = 16;
const DISP_E_TYPEMISMATCH: i32 = 0x8002_0005_u32 as i32;

thread_local! { static DEPTH: Cell<u32> = const { Cell::new(0) }; }

pub(crate) struct Nested;

impl Drop for Nested {
    fn drop(&mut self) {
        DEPTH.set(DEPTH.get() - 1);
    }
}

pub(crate) fn enter() -> Result<Nested, AutoError> {
    if DEPTH.get() == DEEPEST {
        return Err(AutoError::Status(DISP_E_TYPEMISMATCH));
    }
    DEPTH.set(DEPTH.get() + 1);
    Ok(Nested)
}
