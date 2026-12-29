//! `DnaCalc.Uncertain.xll`: the worksheet function `DNACALC.UNCERTAIN` for Excel.
//!
//! DNA Calc has the function built in. A workbook that calls it shows the same values in Excel once this add-in is
//! loaded: File, Open for one session, or Excel's Add-Ins window for good. The function calculates and nothing else: it
//! never reads the workbook. What it calculates is calc-uncertain's, which DNA Calc uses too.
#[cfg(target_arch = "wasm32")]
compile_error!("calc-uncertain-addin is native-only");

use calc_uncertain::{ARGUMENTS, Call, DESCRIPTION, FUNCTION, Fault, Given};
use calc_xll_abi::*;
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The name in the Add-Ins window.
pub const NAME: &str = "DNA Calc uncertainty";
/// The category in the Insert Function window.
pub const CATEGORY: &str = "DNA Calc";
/// Five values and a value back. `$`: Excel may call it from several threads at once.
const TYPES: &str = "QQQQQQ$";

const ERR_VALUE: i32 = 15;
const ERR_NUM: i32 = 36;

static CALLBACK: AtomicUsize = AtomicUsize::new(0);

/// The Excel 2010 SDK's way to hand over the C API entry.
///
/// # Safety
/// `callback` is the host's C API entry and stays valid while the add-in is loaded.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn SetExcel12EntryPt(callback: Callback12) {
    CALLBACK.store(callback as usize, Ordering::Release);
}

#[cfg(windows)]
fn process_callback() -> usize {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut std::ffi::c_void;
        fn GetProcAddress(module: *mut std::ffi::c_void, name: *const u8) -> *mut std::ffi::c_void;
    }
    // SAFETY: both take what they are given here: no name for the program itself, and a text that ends with a zero.
    unsafe { GetProcAddress(GetModuleHandleW(std::ptr::null()), c"MdCallBack12".as_ptr().cast()) as usize }
}
#[cfg(not(windows))]
fn process_callback() -> usize {
    0
}

/// Calls Excel. `FAILED` when there is none.
unsafe fn excel12(function: i32, arguments: &[*mut XlOper12], result: *mut XlOper12) -> i32 {
    let mut address = CALLBACK.load(Ordering::Acquire);
    if address == 0 {
        address = process_callback();
        CALLBACK.store(address, Ordering::Release);
    }
    if address == 0 {
        return FAILED;
    }
    // SAFETY: the address is the host's callback, from SetExcel12EntryPt or the program's documented export.
    let callback: Callback12 = unsafe { std::mem::transmute(address) };
    // SAFETY: the caller hands over live operands.
    unsafe { callback(function, arguments.len() as i32, arguments.as_ptr(), result) }
}

/// Text as an XLOPER12 has it: the number of units, then the units.
fn counted(text: &str) -> Vec<u16> {
    let mut units: Vec<u16> = std::iter::once(0).chain(text.encode_utf16().take(32_767)).collect();
    units[0] = (units.len() - 1) as u16;
    units
}

fn text_of(units: &mut [u16]) -> XlOper12 {
    XlOper12 { value: XlValue12 { string: units.as_mut_ptr() }, xltype: XL_STR }
}

/// An answer that Excel hands back to [`xlAutoFree12`] when it has copied it.
#[repr(C)]
struct Answer {
    oper: XlOper12,
    values: Vec<XlOper12>,
}

fn given_back(mut oper: XlOper12, values: Vec<XlOper12>) -> *mut XlOper12 {
    oper.xltype |= DLL_FREE;
    let mut answer = Box::new(Answer { oper, values });
    if !answer.values.is_empty() {
        answer.oper.value.array.values = answer.values.as_mut_ptr();
    }
    // The operand is the first field of a `repr(C)` struct, so its place is the box's.
    Box::into_raw(answer).cast()
}

/// # Safety
/// `oper` came from this add-in, and Excel has finished with it.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn xlAutoFree12(oper: *mut XlOper12) {
    // SAFETY: only answers of `given_back` carry the bit.
    unsafe {
        if !oper.is_null() && (*oper).xltype & DLL_FREE != 0 {
            drop(Box::from_raw(oper.cast::<Answer>()));
        }
    }
}

/// The values of a list, with its rows and columns. One value is a list of one.
unsafe fn cells(oper: *const XlOper12) -> (i32, i32, Vec<XlOper12>) {
    // SAFETY: Excel hands over live operands, and a list has rows times columns values.
    unsafe {
        let own = oper.read_unaligned();
        if own.xltype & TYPE_MASK != XL_MULTI {
            return (1, 1, vec![own]);
        }
        let array = own.value.array;
        let count = array.rows.max(0) as usize * array.columns.max(0) as usize;
        (array.rows, array.columns, (0..count).map(|at| array.values.add(at).read_unaligned()).collect())
    }
}

unsafe fn given(oper: *const XlOper12) -> Given<i32> {
    // SAFETY: the type of an operand says which of its fields holds the value.
    unsafe {
        let (_, _, own) = cells(oper);
        let [one] = own.as_slice() else { return Given::Other };
        match one.xltype & TYPE_MASK {
            XL_NUM => Given::Number(one.value.number),
            XL_INT => Given::Number(f64::from(one.value.integer)),
            XL_BOOL => Given::Truth(one.value.integer != 0),
            XL_ERR => Given::Error(one.value.integer),
            XL_MISSING | XL_NIL => Given::Empty,
            XL_STR => {
                let length = usize::from(one.value.string.read_unaligned());
                let units: Vec<u16> = (1..=length).map(|at| one.value.string.add(at).read_unaligned()).collect();
                Given::Text(String::from_utf16_lossy(&units))
            }
            _ => Given::Other,
        }
    }
}

fn shown(answer: Result<f64, Fault<i32>>) -> XlOper12 {
    match answer {
        Ok(number) => XlOper12::number(number),
        Err(Fault::Value) => XlOper12::error(ERR_VALUE),
        Err(Fault::Number) => XlOper12::error(ERR_NUM),
        Err(Fault::Given(code)) => XlOper12::error(code),
    }
}

/// `DNACALC.UNCERTAIN(name, low, middle, high, run)`. A list of runs gives a list of values, of the same shape.
///
/// # Safety
/// The arguments are live XLOPER12s for the time of the call.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DnaCalcUncertain(
    name: *mut XlOper12, low: *mut XlOper12, middle: *mut XlOper12, high: *mut XlOper12, run: *mut XlOper12,
) -> *mut XlOper12 {
    // SAFETY: as the function asks of its caller.
    let (call, (rows, columns, runs)) = unsafe { (Call::new(given(name), given(low), given(middle), given(high)), cells(run)) };
    let call = match call {
        Ok(call) => call,
        Err(fault) => return given_back(shown(Err(fault)), Vec::new()),
    };
    // SAFETY: each is a value of a live operand.
    let values: Vec<XlOper12> = runs.iter().map(|run| shown(call.value(unsafe { given(run) }))).collect();
    match values.as_slice() {
        [one] => given_back(*one, Vec::new()),
        [] => given_back(XlOper12::error(ERR_VALUE), Vec::new()),
        _ => given_back(XlOper12 { value: XlValue12 { array: XlArray12 { values: std::ptr::null_mut(), rows, columns } }, xltype: XL_MULTI }, values),
    }
}

/// Registers the function with the names of its arguments and its help.
///
/// # Safety
/// Excel calls it on its main thread.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn xlAutoOpen() -> i32 {
    let mut module = XlOper12::default();
    // SAFETY: the operands live until the calls return.
    unsafe {
        if excel12(XL_GET_NAME, &[], &mut module) != SUCCESS {
            return 0;
        }
        // Module, procedure, types, name, names of the arguments, 1 for a worksheet function, category, shortcut,
        // help topic, help, and help for each argument. Excel cuts the last text short without a space after it.
        let names = ARGUMENTS.map(|(name, _)| name).join(",");
        let mut texts: Vec<Vec<u16>> = ["DnaCalcUncertain", TYPES, FUNCTION, &names, CATEGORY, "", "", DESCRIPTION].into_iter().map(counted)
            .chain(ARGUMENTS.iter().map(|(_, help)| counted(&format!("{help} ")))).collect();
        let mut opers: Vec<XlOper12> = texts.iter_mut().map(|units| text_of(units)).collect();
        opers.insert(4, XlOper12::number(1.0));
        let arguments: Vec<*mut XlOper12> = std::iter::once(&raw mut module).chain(opers.iter_mut().map(|oper| &raw mut *oper)).collect();
        let mut id = XlOper12::default();
        let status = excel12(XLF_REGISTER, &arguments, &mut id);
        excel12(XL_FREE_FN, &[&raw mut module], std::ptr::null_mut());
        i32::from(status == SUCCESS && id.xltype & TYPE_MASK == XL_NUM)
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn xlAutoClose() -> i32 {
    1
}

thread_local! {
    // The answer stays valid until this thread's next call.
    static TITLE: UnsafeCell<(XlOper12, Vec<u16>)> = UnsafeCell::new((XlOper12::default(), Vec::new()));
}

/// The name in the Add-Ins window.
///
/// # Safety
/// `action` is a live XLOPER12.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn xlAddInManagerInfo12(action: *mut XlOper12) -> *mut XlOper12 {
    // SAFETY: as the function asks of its caller.
    let asked = matches!(unsafe { given(action) }, Given::Number(1.0));
    TITLE.with(|held| {
        // SAFETY: the cell belongs to this thread, and no other reference to it is alive.
        let (oper, text) = unsafe { &mut *held.get() };
        *text = counted(NAME);
        *oper = if asked { text_of(text) } else { XlOper12::error(ERR_VALUE) };
        &raw mut *oper
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: the crate is a native add-in and refuses wasm32.
    #[test]
    fn the_function_gives_what_dna_calc_gives() {
        let range = calc_uncertain::Range::new(36.0, 40.0, 44.0).unwrap();
        let mut name = counted("Price");
        let mut opers = [text_of(&mut name), XlOper12::number(36.0), XlOper12::number(40.0), XlOper12::number(44.0)];
        let [name, low, middle, high] = opers.each_mut().map(|oper| &raw mut *oper);
        let mut runs: Vec<XlOper12> = [1.0, 2.0, -1.0].map(XlOper12::number).into();
        let mut list = XlOper12 { value: XlValue12 { array: XlArray12 { values: runs.as_mut_ptr(), rows: 3, columns: 1 } }, xltype: XL_MULTI };
        // SAFETY: every operand lives to the end of the test.
        unsafe {
            let answer = DnaCalcUncertain(name, low, middle, high, &raw mut list);
            let (rows, columns, values) = cells(answer);
            assert_eq!((rows, columns), (3, 1));
            assert_eq!((given(&values[0]), given(&values[1])), (Given::Number(range.value("Price", 1)), Given::Number(range.value("Price", 2))));
            assert_eq!(given(&values[2]), Given::Error(ERR_NUM));
            xlAutoFree12(answer);
            // The three values are not in order.
            let answer = DnaCalcUncertain(name, high, middle, low, &raw mut runs[0]);
            assert_eq!(given(answer), Given::Error(ERR_NUM));
            xlAutoFree12(answer);
        }
    }
}
