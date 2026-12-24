//! A form of CalcForms as an ActiveX control, so that Excel can show it in a custom task pane.
//!
//! The program that drives the pane, such as an Excel-DNA add-in, loads this library and calls
//! [`CalcFormsPaneCreate`]. It gets a control to hand to Excel's `ICTPFactory.CreateCTP`, or to Excel-DNA's
//! `CustomTaskPaneFactory.CreateCustomTaskPane(object, title)`. It says with [`CalcFormsPaneShow`] what the form shows,
//! as the JSON of `dna_forms::wire`, and hears by its callback what the person did. The same JSON drives a panel in
//! DNA Calc. Nothing is registered, and nothing here knows Excel.
//!
//! Everything happens on the thread that made the control, which is the one with Excel's windows.
#![cfg(any(windows, target_arch = "wasm32"))]
#[cfg(target_arch = "wasm32")]
compile_error!("calc-form-pane is native-only");

mod control;
mod letters;
mod window;

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use windows::Win32::Foundation::{E_INVALIDARG, E_POINTER, E_UNEXPECTED, S_OK};
use windows::core::{BSTR, HRESULT, IUnknown, Interface, PCWSTR};

/// Told what the person did, as JSON that lasts for the call. `context` is what the control was made with.
pub type Told = unsafe extern "system" fn(context: *mut c_void, event: PCWSTR);

/// Makes a control. The caller owns the reference in `control`.
///
/// # Safety
/// `control` is a place for a pointer. `told` can be called with `context` until the control is gone.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn CalcFormsPaneCreate(told: Option<Told>, context: *mut c_void, control: *mut *mut c_void) -> HRESULT {
    if control.is_null() {
        return E_POINTER;
    }
    let made = catch_unwind(AssertUnwindSafe(|| control::make(told.map(|told| (told, context)))));
    match made {
        Ok(made) => {
            unsafe { control.write(made.into_raw()) };
            S_OK
        }
        Err(_) => E_UNEXPECTED,
    }
}

/// Shows this form in a control of [`CalcFormsPaneCreate`]. The next form costs only its differences. When the form is
/// refused, `why` gets a text that the caller frees with `SysFreeString`.
///
/// # Safety
/// `control` is one of this library's, `form` ends with a zero, and `why` is null or a place for a text.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn CalcFormsPaneShow(control: *mut c_void, form: PCWSTR, why: *mut BSTR) -> HRESULT {
    let shown = catch_unwind(AssertUnwindSafe(|| {
        let control = unsafe { IUnknown::from_raw_borrowed(&control) }.ok_or("there is no control")?;
        let pane = control::pane_of(control).ok_or("this is not a control of CalcForms")?;
        let form = unsafe { form.to_string() }.map_err(|error| error.to_string())?;
        pane.show(&form)
    }));
    let refused = match shown {
        Ok(Ok(())) => return S_OK,
        Ok(Err(refused)) => refused,
        Err(_) => "the form stopped with a fault".to_owned(),
    };
    if !why.is_null() {
        unsafe { why.write(BSTR::from(refused)) };
    }
    E_INVALIDARG
}
