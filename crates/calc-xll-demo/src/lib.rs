//! DNA Calc's demo add-in (dc-svxa0): a small XLL of our own that makes the add-in boundary
//! visible in the Formula Explorer. One source builds the `.xll` Excel and the Windows host load
//! and the shared object the portable loader loads on Linux.
//!
//! | Function | Type text | What it shows |
//! |---|---|---|
//! | `DnaSparkline(values)` | `QQ` | an array crossing as `xltypeMulti`, two callbacks (MIN and MAX), text back from the add-in's own storage |
//! | `DnaMixColour(first, second, share)` | `QC%C%B` | text and number parameters the host converts before entry, a result the add-in allocates and `xlAutoFree12` releases |
//! | `DnaColourParts(colour)` | `K%C%` | a floating-point array (`FP12`) return |
//! | `DnaDescribe(value)` | `QU` | the operand type the function was handed: a reference stays a reference |
//!
//! The host callback comes through `SetExcel12EntryPt` (the Excel 2010 SDK's export, which both
//! of our loaders call) or, in Excel on Windows, from the process's `MdCallBack12` export.
#[cfg(target_arch = "wasm32")]
compile_error!("calc-xll-demo is native-only");

use calc_xll_abi::*;
use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The name the add-in manager shows.
pub const NAME: &str = "DNA Calc demo add-in";
/// The category its functions register under.
pub const CATEGORY: &str = "DNA Calc demo";
/// The worksheet functions it registers, in registration order.
pub const FUNCTIONS: [&str; 4] = ["DnaSparkline", "DnaMixColour", "DnaColourParts", "DnaDescribe"];

const XLF_MIN: i32 = 6;
const XLF_MAX: i32 = 7;
const ERR_VALUE: i32 = 15;
const ERR_NA: i32 = 42;

static CALLBACK: AtomicUsize = AtomicUsize::new(0);

/// The Excel 2010 SDK's entry-point setter: the host hands over its `MdCallBack12`.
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
    // As the SDK's xlcall.cpp does: the host executable exports MdCallBack12.
    unsafe { GetProcAddress(GetModuleHandleW(std::ptr::null()), c"MdCallBack12".as_ptr().cast()) as usize }
}
#[cfg(not(windows))]
fn process_callback() -> usize {
    0
}

/// `Excel12v`: status `xlretFailed` (32) when no host is bound.
unsafe fn excel12(function: i32, args: &[*mut XlOper12], result: *mut XlOper12) -> i32 {
    let mut address = CALLBACK.load(Ordering::Acquire);
    if address == 0 {
        address = process_callback();
        CALLBACK.store(address, Ordering::Release);
    }
    if address == 0 {
        return FAILED;
    }
    // SAFETY: the address is the host's callback, stored by SetExcel12EntryPt or found as the
    // process's documented export.
    let callback: Callback12 = unsafe { std::mem::transmute(address) };
    unsafe { callback(function, args.len() as i32, args.as_ptr(), result) }
}

/// A length-counted UTF-16 string as XLOPER12 strings are: the count, then the characters.
fn counted(text: &str) -> Vec<u16> {
    let mut units: Vec<u16> = text.encode_utf16().take(32767).collect();
    units.insert(0, units.len() as u16);
    units
}
fn text_oper(units: &mut [u16]) -> XlOper12 {
    XlOper12 {
        value: XlValue12 { string: units.as_mut_ptr() },
        xltype: XL_STR,
    }
}

thread_local! {
    // A result the add-in keeps: valid until this thread's next call, no ownership bit.
    static RESULT: UnsafeCell<(XlOper12, Vec<u16>)> = UnsafeCell::new((XlOper12::default(), Vec::new()));
    static PARTS: UnsafeCell<[u64; 4]> = const { UnsafeCell::new([0; 4]) };
}
fn kept(oper: XlOper12) -> *mut XlOper12 {
    RESULT.with(|cell| unsafe {
        (*cell.get()).0 = oper;
        &raw mut (*cell.get()).0
    })
}
fn kept_text(text: &str) -> *mut XlOper12 {
    RESULT.with(|cell| unsafe {
        let held = &mut *cell.get();
        held.1 = counted(text);
        held.0 = text_oper(&mut held.1);
        &raw mut held.0
    })
}

/// A result the add-in allocates for this call and marks `xlbitDLLFree`: the host copies it and
/// calls [`xlAutoFree12`].
#[repr(C)]
struct Owned {
    oper: XlOper12,
    _text: Vec<u16>,
}
fn owned_text(text: &str) -> *mut XlOper12 {
    let mut units = counted(text);
    let mut oper = text_oper(&mut units);
    oper.xltype |= DLL_FREE;
    // `oper` is the first field of a `repr(C)` struct: the pointer the host hands back to
    // xlAutoFree12 is the box's.
    Box::into_raw(Box::new(Owned { oper, _text: units })).cast()
}

/// # Safety
/// `oper` is a pointer [`owned_text`] returned and the host has finished copying.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn xlAutoFree12(oper: *mut XlOper12) {
    if !oper.is_null() && unsafe { (*oper).xltype } & DLL_FREE != 0 {
        drop(unsafe { Box::from_raw(oper.cast::<Owned>()) });
    }
}

/// The text of a `C%` argument (null-terminated UTF-16).
unsafe fn wide(text: *const u16) -> String {
    if text.is_null() {
        return String::new();
    }
    let mut units = Vec::new();
    while units.len() < 32767 {
        let unit = unsafe { text.add(units.len()).read_unaligned() };
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    String::from_utf16_lossy(&units)
}

/// The numbers of an operand: a number, or the numeric elements of an array (others are skipped,
/// as SUM skips text in a range).
unsafe fn numbers(oper: *const XlOper12) -> Vec<f64> {
    let oper = unsafe { oper.read_unaligned() };
    match oper.xltype & TYPE_MASK {
        XL_NUM => vec![unsafe { oper.value.number }],
        XL_MULTI => {
            let array = unsafe { oper.value.array };
            let count = (array.rows.max(0) as usize) * (array.columns.max(0) as usize);
            (0..count)
                .map(|index| unsafe { array.values.add(index).read_unaligned() })
                .filter(|element| element.xltype & TYPE_MASK == XL_NUM)
                .map(|element| unsafe { element.value.number })
                .collect()
        }
        _ => Vec::new(),
    }
}

const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// The bars of `values` between `low` and `high`: the lowest value is the shortest bar, the
/// highest the tallest; equal values are all the middle bar.
pub fn sparkline(values: &[f64], low: f64, high: f64) -> String {
    values
        .iter()
        .map(|value| {
            if !(high > low) {
                return BARS[3];
            }
            let share = ((value - low) / (high - low)).clamp(0., 1.);
            BARS[((share * 7.).round() as usize).min(7)]
        })
        .collect()
}

/// `DnaSparkline(values)`: one bar per number. The range of the bars is the host's own MIN and
/// MAX of the argument, asked for through the C API from inside the call.
///
/// # Safety
/// `values` is a live XLOPER12 for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DnaSparkline(values: *mut XlOper12) -> *mut XlOper12 {
    let list = unsafe { numbers(values) };
    if list.is_empty() {
        return kept(XlOper12::error(ERR_VALUE));
    }
    let mut bound = [XlOper12::default(), XlOper12::default()];
    for (function, slot) in [XLF_MIN, XLF_MAX].into_iter().zip(&mut bound) {
        let status = unsafe { excel12(function, &[values], slot) };
        if status != SUCCESS || slot.xltype & TYPE_MASK != XL_NUM {
            return kept(XlOper12::error(ERR_NA));
        }
    }
    let (low, high) = unsafe { (bound[0].value.number, bound[1].value.number) };
    kept_text(&sparkline(&list, low, high))
}

/// `#RRGGBB` or `RRGGBB` as its three parts.
pub fn parse_colour(text: &str) -> Option<[u8; 3]> {
    let digits = text.trim().strip_prefix('#').unwrap_or(text.trim());
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let part = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

/// The colour `share` of the way from `first` to `second`, each part rounded half away from zero.
pub fn mix(first: [u8; 3], second: [u8; 3], share: f64) -> [u8; 3] {
    let share = share.clamp(0., 1.);
    std::array::from_fn(|i| {
        (f64::from(first[i]) + (f64::from(second[i]) - f64::from(first[i])) * share).round() as u8
    })
}

/// `DnaMixColour(first, second, share)`: the colour between two `#RRGGBB` colours, `share` of the
/// way from the first (0) to the second (1). A text that is no colour gives `#VALUE!`.
///
/// # Safety
/// `first` and `second` are null-terminated UTF-16 strings, live for the call.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DnaMixColour(first: *const u16, second: *const u16, share: f64) -> *mut XlOper12 {
    let colours = unsafe { (parse_colour(&wide(first)), parse_colour(&wide(second))) };
    let (Some(first), Some(second)) = colours else {
        return kept(XlOper12::error(ERR_VALUE));
    };
    let [r, g, b] = mix(first, second, share);
    owned_text(&format!("#{r:02X}{g:02X}{b:02X}"))
}

/// `DnaColourParts(colour)`: the red, green and blue parts of a `#RRGGBB` colour as a row of
/// three numbers, returned as an FP12 array. A text that is no colour returns a null pointer,
/// which is `#NUM!` in the cell.
///
/// # Safety
/// `colour` is a null-terminated UTF-16 string, live for the call.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DnaColourParts(colour: *const u16) -> *mut Fp12 {
    let Some(parts) = parse_colour(&unsafe { wide(colour) }) else {
        return std::ptr::null_mut();
    };
    PARTS.with(|cell| unsafe {
        // FP12: rows and columns (two 32-bit integers), then the doubles, row by row.
        let words = &mut *cell.get();
        let header = words.as_mut_ptr().cast::<i32>();
        header.write(1);
        header.add(1).write(3);
        for (index, part) in parts.into_iter().enumerate() {
            words[index + 1] = f64::from(part).to_bits();
        }
        words.as_mut_ptr().cast()
    })
}

/// What an operand is, in xlcall.h's words, with its size or value.
///
/// # Safety
/// `oper` is a live XLOPER12.
pub unsafe fn describe(oper: *const XlOper12) -> String {
    let oper = unsafe { oper.read_unaligned() };
    match oper.xltype & TYPE_MASK {
        XL_NUM => format!("xltypeNum {}", unsafe { oper.value.number }),
        XL_STR => {
            let length = unsafe { oper.value.string.read_unaligned() };
            format!("xltypeStr of {length} characters")
        }
        XL_BOOL => format!("xltypeBool {}", if (unsafe { oper.value.integer }) != 0 { "TRUE" } else { "FALSE" }),
        XL_ERR => format!("xltypeErr {}", unsafe { oper.value.integer }),
        XL_MULTI => {
            let array = unsafe { oper.value.array };
            format!("xltypeMulti of {} rows and {} columns", array.rows, array.columns)
        }
        XL_MISSING => "xltypeMissing".to_owned(),
        XL_NIL => "xltypeNil".to_owned(),
        XL_SREF => {
            let area = unsafe { oper.value.single_reference.rectangle };
            format!(
                "xltypeSRef of {} rows and {} columns on the calling sheet",
                area.row_last - area.row_first + 1,
                area.col_last - area.col_first + 1
            )
        }
        XL_REF => "xltypeRef (a reference with its sheet)".to_owned(),
        XL_INT => format!("xltypeInt {}", unsafe { oper.value.integer }),
        other => format!("xltype {other:#x}"),
    }
}

/// `DnaDescribe(value)`: names the operand the function was handed. Registered as `U`, so a
/// reference arrives as a reference and is not read.
///
/// # Safety
/// `value` is a live XLOPER12 for the duration of the call.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DnaDescribe(value: *mut XlOper12) -> *mut XlOper12 {
    kept_text(&unsafe { describe(value) })
}

struct Registration {
    procedure: &'static str,
    type_text: &'static str,
    arguments: &'static str,
    help: &'static str,
    argument_help: &'static [&'static str],
}
const REGISTRATIONS: [Registration; 4] = [
    Registration {
        procedure: "DnaSparkline",
        type_text: "QQ",
        arguments: "values",
        help: "Draws one bar per number, from the lowest value to the highest.",
        argument_help: &["The numbers to draw: a range or an array."],
    },
    Registration {
        procedure: "DnaMixColour",
        type_text: "QC%C%B",
        arguments: "first,second,share",
        help: "Mixes two colours written as #RRGGBB.",
        argument_help: &[
            "The colour at share 0.",
            "The colour at share 1.",
            "How far from the first colour to the second, from 0 to 1.",
        ],
    },
    Registration {
        procedure: "DnaColourParts",
        type_text: "K%C%",
        arguments: "colour",
        help: "Returns the red, green and blue parts of a colour as three numbers.",
        argument_help: &["A colour written as #RRGGBB."],
    },
    Registration {
        procedure: "DnaDescribe",
        type_text: "QU",
        arguments: "value",
        help: "Names the XLOPER12 type the add-in was handed for the argument.",
        argument_help: &["Anything: a number, text, an array, a reference or nothing."],
    },
];

/// Registers the functions with their argument names, category and help.
///
/// # Safety
/// Called by the host on its main thread after it bound its callback.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn xlAutoOpen() -> i32 {
    let mut module = XlOper12::default();
    if unsafe { excel12(XL_GET_NAME, &[], &mut module) } != SUCCESS {
        return 0;
    }
    let mut registered = true;
    for function in &REGISTRATIONS {
        // xlfRegister: module, procedure, type text, function name, argument names, macro type
        // (1: a worksheet function), category, shortcut, help topic, function help, argument help.
        let mut texts: Vec<Vec<u16>> = [
            function.procedure,
            function.type_text,
            function.procedure,
            function.arguments,
            CATEGORY,
            "",
            "",
            function.help,
        ]
        .into_iter()
        .chain(function.argument_help.iter().copied())
        .map(counted)
        .collect();
        let mut opers: Vec<XlOper12> = texts.iter_mut().map(|units| text_oper(units)).collect();
        opers.insert(4, XlOper12::number(1.));
        let mut arguments = vec![&raw mut module];
        arguments.extend(opers.iter_mut().map(|oper| oper as *mut XlOper12));
        let mut id = XlOper12::default();
        let status = unsafe { excel12(XLF_REGISTER, &arguments, &mut id) };
        registered &= status == SUCCESS && id.xltype & TYPE_MASK == XL_NUM;
    }
    unsafe { excel12(XL_FREE_FN, &[&raw mut module], std::ptr::null_mut()) };
    i32::from(registered)
}

/// # Safety
/// Called by the host on its main thread.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn xlAutoClose() -> i32 {
    1
}

/// The add-in manager's long name for the add-in (action 1); `#VALUE!` for any other action.
///
/// # Safety
/// `action` is a live XLOPER12.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn xlAddInManagerInfo12(action: *mut XlOper12) -> *mut XlOper12 {
    let action = unsafe { action.read_unaligned() };
    let one = match action.xltype & TYPE_MASK {
        XL_NUM => (unsafe { action.value.number }) == 1.,
        XL_INT => (unsafe { action.value.integer }) == 1,
        _ => false,
    };
    if one { kept_text(NAME) } else { kept(XlOper12::error(ERR_VALUE)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Native-only: the crate is a native add-in and refuses wasm32.
    #[test]
    fn the_sparkline_spans_the_lowest_to_the_highest_bar() {
        assert_eq!(sparkline(&[1., 2., 3., 4., 5., 6., 7., 8.], 1., 8.), "▁▂▃▄▅▆▇█");
        assert_eq!(sparkline(&[5., 5.], 5., 5.), "▄▄");
        assert_eq!(sparkline(&[0., 10., 5.], 0., 10.), "▁█▅");
    }

    /// Native-only: the crate is a native add-in and refuses wasm32.
    #[test]
    fn colours_parse_and_mix() {
        assert_eq!(parse_colour("#FF8000"), Some([255, 128, 0]));
        assert_eq!(parse_colour("ff8000"), Some([255, 128, 0]));
        assert_eq!(parse_colour("#FF80"), None);
        assert_eq!(parse_colour("#GG8000"), None);
        assert_eq!(mix([0, 0, 0], [255, 255, 255], 0.5), [128, 128, 128]);
        assert_eq!(mix([255, 0, 0], [0, 0, 255], 0.25), [191, 0, 64]);
        assert_eq!(mix([255, 0, 0], [0, 0, 255], 7.), [0, 0, 255]);
    }
}
