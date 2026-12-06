//! Edge-number probes for dc-vs2xl.4 (the semantics atlas, numbers at the edges: the C API).
//! Opt-in: registered only when `edge-numbers.enable` sits beside the module or
//! `DNA_XLL_EDGE_NUMBERS` is set, so the X1 registrations and their cases are unchanged.
//!
//! A *word* is the 16 hex digits of a binary64, given to the add-in as text. A formula can then
//! hand the add-in values no worksheet formula produces: -0 (every tested worksheet producer
//! gives +0), the subnormals a cell write turns into +0, NaN and the infinities. Each probe
//! reports numbers as `bits=<word>`, so the answers compare as strings in Excel and in the hosts.
//!
//! - `MyEdgeNum(word)` (`BQ`), `MyEdgePtr(word)` (`EQ`) and `MyEdgeOper(word)` (`QQ`) return the
//!   word as a double through each return kind. A malformed word gives #VALUE! through `Q` and
//!   the quiet NaN `7ff8000000000001` through `B` and `E`.
//! - `MyEdgeMulti(word, word)` (`QQQ`) returns the two words as a 1x2 xltypeMulti, and
//!   `MyEdgeFp(word, word)` (`K%QQ`) as a 1x2 FP12 array.
//! - `MyEdgeXlf(fn, a1, ..., a9)` (`QQQQQQQQQQQ`) calls `Excel12(fn, ...)` like `MyXlf`, except
//!   that a text argument `#w:<word>` becomes an xltypeNum operand holding those bits. It reports
//!   `code|type|value`, numbers as `bits=<word>` and arrays element by element.
//! - `MyEdgeArg(x)` (`QB`) reports the bits of the double Excel passes for a `B` argument.
use super::*;

pub(super) unsafe fn register_all(module: &XlOper12) -> bool {
    [
        ("MyEdgeNum", "BQ"),
        ("MyEdgePtr", "EQ"),
        ("MyEdgeOper", "QQ"),
        ("MyEdgeMulti", "QQQ"),
        ("MyEdgeFp", "K%QQ"),
        ("MyEdgeXlf", "QQQQQQQQQQQ"),
        ("MyEdgeArg", "QB"),
    ]
    .into_iter()
    .all(|(procedure, signature)| unsafe { register(module, procedure, signature, procedure) })
}

/// The quiet NaN a `B` or `E` probe returns for a malformed word.
const MALFORMED: u64 = 0x7ff8_0000_0000_0001;

/// The binary64 a word names: exactly 16 hex digits, either case.
pub(super) fn word(text: &str) -> Option<f64> {
    (text.len() == 16 && text.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u64::from_str_radix(text, 16).ok().map(f64::from_bits))
        .flatten()
}
unsafe fn word_of(oper: *const XlOper12) -> Option<f64> {
    let oper = unsafe { oper.read_unaligned() };
    if oper.xltype & TYPE_MASK != XL_STR {
        return None;
    }
    word(&unsafe { counted_text(oper.value.string) })
}
/// The bits of a number, in the probes' report form.
pub(super) fn bits(number: f64) -> String {
    format!("bits={:016x}", number.to_bits())
}
unsafe fn edge_value(oper: &XlOper12) -> String {
    unsafe {
        match oper.xltype & TYPE_MASK {
            XL_NUM => bits(oper.value.number),
            XL_MULTI => {
                let array = oper.value.array;
                let count = (array.rows.max(0) as usize) * (array.columns.max(0) as usize);
                let items = (0..count)
                    .map(|n| {
                        let item = &*array.values.add(n);
                        format!("{}:{}", type_name(item.xltype), edge_value(item))
                    })
                    .collect::<Vec<_>>();
                format!("{}x{}[{}]", array.rows, array.columns, items.join(";"))
            }
            _ => describe_value(oper),
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "system" fn MyEdgeNum(text: *mut XlOper12) -> f64 {
    unsafe { word_of(text) }.unwrap_or(f64::from_bits(MALFORMED))
}
thread_local! {
    static POINTED: std::cell::Cell<f64> = const { std::cell::Cell::new(0.) };
    static EDGE_MULTI: UnsafeCell<[XlOper12; 2]> = UnsafeCell::new([XlOper12::default(); 2]);
    static EDGE_FP: UnsafeCell<[f64; 3]> = const { UnsafeCell::new([0.; 3]) };
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn MyEdgePtr(text: *mut XlOper12) -> *const f64 {
    let number = unsafe { word_of(text) }.unwrap_or(f64::from_bits(MALFORMED));
    POINTED.with(|cell| {
        cell.set(number);
        cell.as_ptr().cast_const()
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn MyEdgeOper(text: *mut XlOper12) -> *mut XlOper12 {
    match unsafe { word_of(text) } {
        Some(number) => returned(XlOper12::number(number)),
        None => returned(XlOper12::error(15)),
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn MyEdgeMulti(a: *mut XlOper12, b: *mut XlOper12) -> *mut XlOper12 {
    let (Some(a), Some(b)) = (unsafe { word_of(a) }, unsafe { word_of(b) }) else {
        return returned(XlOper12::error(15));
    };
    EDGE_MULTI.with(|cell| unsafe {
        let items = &mut *cell.get();
        *items = [XlOper12::number(a), XlOper12::number(b)];
        returned(XlOper12 {
            value: XlValue12 {
                array: XlArray12 {
                    values: items.as_mut_ptr(),
                    rows: 1,
                    columns: 2,
                },
            },
            xltype: XL_MULTI,
        })
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn MyEdgeFp(a: *mut XlOper12, b: *mut XlOper12) -> *mut Fp12 {
    let a = unsafe { word_of(a) }.unwrap_or(f64::from_bits(MALFORMED));
    let b = unsafe { word_of(b) }.unwrap_or(f64::from_bits(MALFORMED));
    EDGE_FP.with(|cell| unsafe {
        let slots = &mut *cell.get();
        // rows = 1 and columns = 2 as two i32 in the first slot, then the doubles.
        slots[0] = f64::from_bits((2u64 << 32) | 1);
        slots[1] = a;
        slots[2] = b;
        slots.as_mut_ptr().cast::<Fp12>()
    })
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn MyEdgeXlf(
    a0: *mut XlOper12,
    a1: *mut XlOper12,
    a2: *mut XlOper12,
    a3: *mut XlOper12,
    a4: *mut XlOper12,
    a5: *mut XlOper12,
    a6: *mut XlOper12,
    a7: *mut XlOper12,
    a8: *mut XlOper12,
    a9: *mut XlOper12,
) -> *mut XlOper12 {
    let Some(function) = function_number(unsafe { &*a0 }) else {
        return returned(XlOper12::error(15));
    };
    let mut list = [a1, a2, a3, a4, a5, a6, a7, a8, a9]
        .iter()
        .map(|&p| unsafe {
            let oper = p.read_unaligned();
            let marked = (oper.xltype & TYPE_MASK == XL_STR)
                .then(|| counted_text(oper.value.string))
                .and_then(|text| text.strip_prefix("#w:").and_then(word));
            marked.map_or(oper, XlOper12::number)
        })
        .collect::<Vec<_>>();
    while list
        .last()
        .is_some_and(|o| o.xltype & TYPE_MASK == XL_MISSING)
    {
        list.pop();
    }
    let pointers = list
        .iter_mut()
        .map(|o| o as *mut XlOper12)
        .collect::<Vec<_>>();
    let mut result = XlOper12::default();
    let code = unsafe { call(function, &pointers, &mut result) };
    let text = format!("{code}|{}|{}", type_name(result.xltype), unsafe {
        edge_value(&result)
    });
    unsafe { release(code, &mut result) };
    returned_text(&text)
}
#[unsafe(no_mangle)]
pub extern "system" fn MyEdgeArg(x: f64) -> *mut XlOper12 {
    returned_text(&bits(x))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Native-only: the fixture module exists only in the Windows build of the XLL.
    #[test]
    fn words_name_exact_bits() {
        assert_eq!(word("8000000000000000").map(f64::to_bits), Some(1 << 63));
        assert_eq!(word("000FFFFFFFFFFFFF").map(f64::to_bits), Some(0x000f_ffff_ffff_ffff));
        assert_eq!(word("7ff8000000000000").map(f64::is_nan), Some(true));
        assert_eq!(word("0x00000000000001"), None);
        assert_eq!(word("+000000000000001"), None);
        assert_eq!(word("000000000000001"), None);
        assert_eq!(bits(-0.), "bits=8000000000000000");
    }
}
