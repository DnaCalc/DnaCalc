//! What Excel's add-in manager and `regsvr32` call.
use crate::register;
use calc_xll_abi::{TYPE_MASK, XL_INT, XL_NUM, XL_STR, XlOper12, XlValue12};
use std::cell::UnsafeCell;
use windows::{Win32::Foundation::S_OK, core::HRESULT};

/// Excel's `#VALUE!` in an XLOPER12.
const ERR_VALUE: i32 = 15;

/// Excel opens the add-in. A clock that is not registered shows `#N/A`, so say so instead of failing quietly.
#[unsafe(no_mangle)]
pub extern "system" fn xlAutoOpen() -> i32 {
    if let Err(error) = register::add() {
        register::tell(&format!("The DNA Calc clock could not be registered for you, so its cells show #N/A.\n\n{error}"));
    }
    1
}

#[unsafe(no_mangle)]
pub extern "system" fn xlAutoClose() -> i32 {
    1
}

/// The person cleared the add-in's tick in the Add-Ins window.
#[unsafe(no_mangle)]
pub extern "system" fn xlAutoRemove() -> i32 {
    let _ = register::remove();
    1
}

thread_local! {
    // The answer stays valid until this thread's next call.
    static NAME: UnsafeCell<(XlOper12, Vec<u16>)> = UnsafeCell::new((XlOper12::default(), Vec::new()));
}

/// The name in the Add-Ins window.
///
/// # Safety
/// `action` is a live XLOPER12.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn xlAddInManagerInfo12(action: *mut XlOper12) -> *mut XlOper12 {
    // SAFETY: Excel hands over a live operand; its type says which field holds the number.
    let asked = unsafe {
        let action = action.read_unaligned();
        match action.xltype & TYPE_MASK {
            XL_NUM => action.value.number == 1.0,
            XL_INT => action.value.integer == 1,
            _ => false,
        }
    };
    NAME.with(|held| {
        // SAFETY: the cell belongs to this thread, and no other reference to it is alive.
        let (oper, text) = unsafe { &mut *held.get() };
        *oper = if asked {
            *text = "\0DNA Calc clock".encode_utf16().collect();
            text[0] = (text.len() - 1) as u16;
            XlOper12 { value: XlValue12 { string: text.as_mut_ptr() }, xltype: XL_STR }
        } else {
            XlOper12::error(ERR_VALUE)
        };
        &raw mut *oper
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    register::add().map_or_else(|error| error.code(), |()| S_OK)
}

#[unsafe(no_mangle)]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    register::remove().map_or_else(|error| error.code(), |()| S_OK)
}
