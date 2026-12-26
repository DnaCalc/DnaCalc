use calc_xll_abi::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The host callback, 0 until known. An embedded host (python.exe, dotnet.exe, a test binary)
/// sets it through `DnaCalcSetShimCallback12`; otherwise the first call looks `MdCallBack12` up
/// in the main executable once and keeps the answer (dc-xiqbe.3).
static CALLBACK: AtomicUsize = AtomicUsize::new(0);

/// Bind the host callback that `Excel12v` forwards to; null unbinds it.
#[unsafe(no_mangle)]
pub extern "system" fn DnaCalcSetShimCallback12(callback: Option<Callback12>) {
    CALLBACK.store(callback.map_or(0, |f| f as usize), Ordering::Release);
}

#[cfg(windows)]
fn resolve_main_callback() -> usize {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }
    let main = unsafe { GetModuleHandleW(std::ptr::null()) };
    if main.is_null() {
        return 0;
    }
    let address = unsafe { GetProcAddress(main, c"MdCallBack12".as_ptr().cast()) } as usize;
    if address != 0 {
        CALLBACK.store(address, Ordering::Release);
    }
    address
}
#[cfg(not(windows))]
fn resolve_main_callback() -> usize {
    0
}

#[unsafe(no_mangle)]
pub extern "system" fn XLCallVer() -> i32 {
    12 * 256
}

#[repr(C)]
pub struct FormulaInfo {
    pub mode: i32,
    pub characters: i32,
    pub text: *const u16,
    pub first: i32,
    pub last: i32,
    pub caret: i32,
}

/// Ready is the actual state of the headless X1 shell. Its remaining fields are undefined
/// by the API in ready mode, so leave them untouched.
/// # Safety
/// `info` must point to a writable FormulaInfo for xlGetFmlaInfo.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn LPenHelper(code: i32, info: *mut FormulaInfo) -> i32 {
    if code != 16398 || info.is_null() {
        return -1;
    }
    unsafe {
        (*info).mode = 0;
    }
    0
}

/// # Safety
/// Arguments and result follow the Excel12v ABI and remain valid during the callback.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Excel12v(
    function: i32,
    result: *mut XlOper12,
    count: i32,
    args: *const *mut XlOper12,
) -> i32 {
    let address = CALLBACK.load(Ordering::Acquire);
    let address = if address != 0 { address } else { resolve_main_callback() };
    if address == 0 {
        return FAILED;
    }
    let callback: Callback12 = unsafe { std::mem::transmute(address) };
    unsafe { callback(function, count, args, result) }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Native-only: checks the companion DLL ABI and the headless shell's edit mode.
    #[test]
    fn version_and_ready_mode() {
        assert_eq!(XLCallVer(), 3072);
        let mut info = FormulaInfo {
            mode: 9,
            characters: 99,
            text: std::ptr::null(),
            first: 7,
            last: 8,
            caret: 9,
        };
        assert_eq!(unsafe { LPenHelper(16398, &mut info) }, 0);
        assert_eq!((info.mode, info.characters, info.first), (0, 99, 7));
        assert_eq!(unsafe { LPenHelper(0, &mut info) }, -1);
    }

    unsafe extern "system" fn answer(function: i32, count: i32, _args: *const *mut XlOper12, _result: *mut XlOper12) -> i32 {
        function * 100 + count
    }
    /// Native-only: the bound callback, not the executable's export, answers Excel12v.
    #[test]
    fn set_callback_routes_excel12v_and_unbinding_fails() {
        DnaCalcSetShimCallback12(Some(answer));
        assert_eq!(unsafe { Excel12v(7, std::ptr::null_mut(), 3, std::ptr::null()) }, 703);
        assert_eq!(unsafe { Excel12v(8, std::ptr::null_mut(), 0, std::ptr::null()) }, 800);
        DnaCalcSetShimCallback12(None);
        assert_eq!(unsafe { Excel12v(7, std::ptr::null_mut(), 3, std::ptr::null()) }, FAILED);
    }
}
