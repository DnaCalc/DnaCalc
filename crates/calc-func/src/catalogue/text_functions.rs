//! The text functions family fragment ported from OxFunc (functions/ at 6fca3518:
//! text_slice_family.rs, text_b_compat_family.rs, text_search_replace_family.rs,
//! text_scalar_misc.rs, text_unicode_fn.rs, excel_casing.rs, clean_fn.rs, exact_fn.rs, t_fn.rs,
//! concat_family.rs and textjoin.rs). The kernels are in [`crate::ported::text_kernels`];
//! arguments are read by worksheet coercion ([`super::kit`]).
//!
//! LEN/MID/FIND/SEARCH/REPLACE read the workbook's CompatibilityVersion: Version 1 counts
//! UTF-16 units and Version 2 counts valid surrogate pairs once. The B functions keep their
//! separate policies: LENB/MIDB/FINDB/SEARCHB/REPLACEB count units, while LEFTB/RIGHTB count
//! characters under a single-byte language.
//! SEARCH's wildcard matcher consumes UTF-16 units in both versions; only its candidate
//! starts and returned positions use the compatibility-dependent character count.
//!
//! A text result longer than a cell holds is #VALUE! for REPT, and #CALC! for CONCAT,
//! CONCATENATE and TEXTJOIN (OxFunc's rule). The casing functions (UPPER, LOWER, PROPER) read
//! characters, an unpaired surrogate passed through as it is.

use super::kit::{Grid, fail, grid, num, num_without_logical, out, out_text, text_arg};
use crate::coerce;
use crate::kernel::{Exit, Site, Step};
use crate::locale::LocaleId;
use crate::ported::text_kernels as k;

use crate::value::{
    CalcValue, CoreRef, EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText, WorksheetErrorCode,
};

/// F2's families take codes from 200 up, clear of the other lanes' families.
use calc_catalogue::ported::text_functions::{CODE, ENTRIES as DECLARATIONS};

/// Microsoft Compatibility Versions: LEN/MID/FIND/SEARCH/REPLACE change their counting.
/// https://support.microsoft.com/en-gb/excel/compatibility-versions
/// Missing legacy services retain Version 1. An explicit unsupported version is a typed refusal.
fn count_surrogate_pairs(site: &Site<'_>) -> Step<bool> {
    match site
        .environment()
        .map_or(1, |environment| environment.compatibility_version)
    {
        1 => Ok(false),
        2 => Ok(true),
        _ => Err(site.not_modelled(None)),
    }
}
/// A text result of a casing kernel. An unpaired surrogate passes through unchanged and is no
/// letter (Excel 16.0, 2026-12-16, sweep280 text/casing.txt: UPPER, LOWER and PROPER of a lone
/// high or low surrogate give it back; PROPER of a, a high surrogate, b capitalizes the b; LOWER
/// of Σ and a high surrogate is σ).
fn cased(site: &Site<'_>, a: &[CalcValue], kernel: fn(&ExcelText) -> ExcelText) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    Ok(CalcValue::text(kernel(&text)))
}

/// The byte functions (LENB, LEFTB, RIGHTB, MIDB, FINDB, SEARCHB, REPLACEB) count as their
/// character twins do (Excel 16.0.20527 under en-ZA, the catalogue's sheet dczsn3_bytes), unless
/// the language is a double-byte one, where Excel counts a double-byte character as two bytes:
/// refused under the ja-JP, ko-KR and zh-CN profiles (bead dc-zsn.3).
fn single_byte(site: &Site<'_>) -> Step<()> {
    match site.environment().and_then(|e| e.profile.as_ref()) {
        Some(p) if matches!(p.id, LocaleId::JaJp | LocaleId::KoKr | LocaleId::ZhCn) => {
            Err(site.not_modelled(None))
        }
        _ => Ok(()),
    }
}

/// The optional count of LEFT, RIGHT, LEFTB and RIGHTB: 1 when the call does not reach it.
fn side_count(site: &Site<'_>, a: &[CalcValue]) -> Step<usize> {
    if a.len() < 2 {
        return Ok(1);
    }
    let n = num(site, a, 1)?;
    k::nonnegative_count(n, true).map_err(Exit::Error)
}

fn left(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    let count = side_count(site, a)?;
    Ok(CalcValue::text(k::take_left(&text, count)))
}

fn right(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    let count = side_count(site, a)?;
    Ok(CalcValue::text(k::take_right(&text, count)))
}

/// Version 1 MID and every MIDB count UTF-16 units (dc-fl2 records individual surrogate halves).
/// Version 2 MID counts each valid surrogate pair once.
fn mid(site: &Site<'_>, a: &[CalcValue], bytes: bool) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    let start = num(site, a, 1)?;
    let count = num(site, a, 2)?;
    // MIDB admits a start only up to the signed 32-bit bound (live Excel, dc-j9k.362); MID reads one past it.
    if bytes && start >= 2147483648.0 {
        return Err(Exit::Error(WorksheetErrorCode::Value));
    }
    let start = k::mid_start(start).map_err(Exit::Error)?;
    let count = k::nonnegative_count(count, false).map_err(Exit::Error)?;
    Ok(CalcValue::text(k::take_mid(
        &text,
        start,
        count,
        !bytes && count_surrogate_pairs(site)?,
    )))
}

/// The optional start of FIND and SEARCH: 1 when the call does not reach it or leaves it empty.
fn start(site: &Site<'_>, a: &[CalcValue]) -> Step<usize> {
    match a.get(2) {
        None => Ok(1),
        Some(value) if value.is_missing() => Ok(1),
        Some(_) => {
            let n = num(site, a, 2)?;
            k::positive(k::date_integer_floor(n)).map_err(Exit::Error)
        }
    }
}

fn find(site: &Site<'_>, a: &[CalcValue], bytes: bool) -> Step<CalcValue> {
    let needle = text_arg(site, a, 0)?;
    let hay = text_arg(site, a, 1)?;
    let start = start(site, a)?;
    out(
        site,
        k::find(&needle, &hay, start, !bytes && count_surrogate_pairs(site)?),
    )
}

/// SEARCH and SEARCHB: find_text is a wildcard pattern ([`super::wildcard`]) of at most 255
/// UTF-16 code units, a longer one #VALUE! whatever it holds (Excel 16.0, 2026-12-16, sweep280
/// text/limit.txt: 255 a's match, 256 a's, 256 ?'s, 128 ~*'s and 128 emoji are #VALUE!, 254 a's
/// and a final ~ match).
fn search(site: &Site<'_>, a: &[CalcValue], bytes: bool) -> Step<CalcValue> {
    let needle = text_arg(site, a, 0)?;
    let hay = text_arg(site, a, 1)?;
    let start = start(site, a)?;
    if needle.len_utf16_code_units() > 255 {
        return fail(WorksheetErrorCode::Value);
    }
    match k::search(&needle, &hay, start, !bytes && count_surrogate_pairs(site)?) {
        Ok(Some(position)) => site.number(position),
        Ok(None) => fail(WorksheetErrorCode::Value),
        Err(_) => Err(site.not_modelled(None)),
    }
}

fn replace(site: &Site<'_>, a: &[CalcValue], bytes: bool) -> Step<CalcValue> {
    let old = text_arg(site, a, 0)?;
    let start = num(site, a, 1)?;
    let count = num(site, a, 2)?;
    let new = text_arg(site, a, 3)?;
    let start = k::positive(k::date_integer_floor(start)).map_err(Exit::Error)?;
    if start >= 32768 {
        return fail(WorksheetErrorCode::Value);
    }
    let count = k::date_integer_floor(count);
    if !count.is_finite() || !(0.0..32768.0).contains(&count) {
        return fail(WorksheetErrorCode::Value);
    }
    let count = count as usize;
    capped(
        k::replace(
            &old,
            start,
            count,
            &new,
            !bytes && count_surrogate_pairs(site)?,
        ),
        WorksheetErrorCode::Value,
    )
}

/// A text result, or `code` when it is longer than a cell holds.
fn capped(text: ExcelText, code: WorksheetErrorCode) -> Step<CalcValue> {
    if text.len_utf16_code_units() > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
        return fail(code);
    }
    Ok(CalcValue::text(text))
}

/// The cells an argument of CONCAT or TEXTJOIN gives, in row-major order: a reference's cells
/// (a blank cell as Empty) or an array's elements, or the argument itself. A union of areas is
/// #VALUE!, as a TEXTJOIN delimiter too (Excel 16.0, sweep280 grid: CONCAT((A1:A2,B1:B3)),
/// TEXTJOIN(", ",TRUE,(A1:A2,B1:B3)) and TEXTJOIN((A1:A2,B1:B3),TRUE,{"a";"b"})).
fn cells(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut crate::call::EvalServices<'_>,
) -> Step<Grid> {
    if super::kit::is_union(&a[index]) {
        return fail(WorksheetErrorCode::Value);
    }
    grid(site, a, index, sv)
}

/// One cell's text for CONCAT and TEXTJOIN.
fn cell_text(site: &Site<'_>, index: usize, value: &CalcValue) -> Step<Vec<u16>> {
    // A function value is #VALUE! through coerce::text (dc-effu3: CONCAT(RATE) is #VALUE!).
    if value.callable_value().is_none() && matches!(value.core_ref(), CoreRef::Array(_) | CoreRef::Reference(_)) {
        return Err(site.not_modelled(Some(index)));
    }
    Ok(site.argument(index, coerce::text(value))?.into_owned())
}

/// The first argument of `a[from..]` that is an error value itself. CONCAT and TEXTJOIN prepare
/// their arguments in order before reading any reference or array: an error given as an argument
/// is the result, ahead of an error in a cell and of a result too long (Excel 16.0, 2026-12-16,
/// sweep280 text/textjoin3.txt: CONCAT(A8,1/0) is #DIV/0! with #N/A in A8, CONCAT of 32,767 a's,
/// "b" and NA() #N/A, while CONCAT of 32,767 a's, "b" and a cell holding #N/A is #CALC!).
fn argument_error(a: &[CalcValue], from: usize) -> Step<()> {
    match a.iter().skip(from).find_map(direct_error) {
        Some(code) => fail(code),
        None => Ok(()),
    }
}

/// The error a value is, a function value (a LAMBDA) apart: that one is #VALUE! where its text
/// is read (dc-effu3; sweep280 grid: TEXTJOIN(LAMBDA(x,x),TRUE,{"a";"b"}) is #VALUE!).
fn direct_error(value: &CalcValue) -> Option<WorksheetErrorCode> {
    value.callable_value().is_none().then(|| value.as_error()).flatten()
}

fn concat(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut crate::call::EvalServices<'_>,
) -> Step<CalcValue> {
    argument_error(a, 0)?;
    let mut joined: Vec<u16> = Vec::new();
    for index in 0..a.len() {
        let g = cells(site, a, index, sv)?;
        for value in &g.cells {
            let units = cell_text(site, index, value)?;
            if joined.len() + units.len() > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
                return fail(WorksheetErrorCode::Calc);
            }
            joined.extend_from_slice(&units);
        }
    }
    Ok(CalcValue::text(ExcelText::from_utf16_code_units(joined)))
}

/// T of one argument or array element: text as it is, an error as itself, anything else empty
/// text. A reference is read at the first cell of its first area, of any size, as N reads it
/// (Excel 16.0.20625, Formula2, lane fxc1: T(A2:A3) is A2's text, as are T((A2,C2)) and
/// T(INDEX(C2:C3,0,1)); ROWS(T(C2:C3)) is 1; T({"a";"b"}) spills). T takes no text longer than 255
/// UTF-16 code units: from a cell it is empty text, and as a value, computed or an array's element,
/// #VALUE! (Excel 16.0.20625, 2026-12-17, sweep280 complex r3/LONG, LONG2: with A1 holding 255 zeros and
/// a 1, typed or computed, `=LEN(T(A1))`, `=LEN(T(INDEX(A1:A2,1)))` and `=LEN(T(LET(x,A1,x)))` are 0 and
/// `=IMABS(T(A1))` is #NUM!, as IMABS("") is; `=LEN(T(A1&""))`, `=LEN(T(REPT("a",256)))` and the first
/// place of `=LEN(T(HSTACK(A1,B1)))` are #VALUE!; 255 characters are kept either way).
fn t_of(
    site: &Site<'_>,
    argument: &CalcValue,
    services: &mut crate::call::EvalServices<'_>,
) -> Step<CalcValue> {
    let (value, from_cell) = match argument.core_ref() {
        CoreRef::Reference(reference) => {
            let first = crate::value::GridArea::cell(reference.areas()[0].first());
            (super::information::referenced(site, first, services)?, true)
        }
        _ => (argument.clone(), false),
    };
    match value.core_ref() {
        // A function value is #VALUE! (dc-effu3: T(RATE)).
        _ if value.callable_value().is_some() => fail(WorksheetErrorCode::Value),
        CoreRef::Text(text) if text.len_utf16_code_units() <= 255 => Ok(value),
        CoreRef::Text(_) if !from_cell => fail(WorksheetErrorCode::Value),
        CoreRef::Error(code) => fail(code),
        CoreRef::Text(_) | CoreRef::Number(_) | CoreRef::Logical(_) | CoreRef::Empty | CoreRef::Missing
            if value.callable_value().is_none() =>
        {
            Ok(CalcValue::text(ExcelText::from_utf16_code_units(Vec::new())))
        }
        _ => Err(site.not_modelled(Some(0))),
    }
}

fn concatenate(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let mut joined: Vec<u16> = Vec::new();
    for index in 0..a.len() {
        let units = cell_text(site, index, &a[index])?;
        joined.extend_from_slice(&units);
    }
    // A result longer than a cell holds is cut to its first 32,767 UTF-16 code units, as &'s is
    // (dc-fl2, Excel 16.0.20527: LEN(CONCATENATE(REPT("a",32767),"b")) is 32,767; CONCAT's is
    // #CALC!).
    joined.truncate(EXCEL_TEXT_MAX_UTF16_CODE_UNITS);
    Ok(CalcValue::text(ExcelText::from_utf16_code_units(joined)))
}

/// TEXTJOIN's delimiters: one text, or each cell of a reference or an array in turn, used in
/// order and again from the first (Microsoft's TEXTJOIN page: a range of delimiters). A reference
/// of several areas (a 3-D reference) gives the cells of each area in its order (Excel 16.0.20430,
/// 2026-10-25, dc-6au, sheets Ja, Fe and Ma holding 1, 2, 3 in A1 and 100, 200, 300 in A2:
/// `=TEXTJOIN(Ja:Ma!A1,1,"a","b")` "a1b", `=TEXTJOIN(Ja:Ma!A1:A2,1,"a","b","c")` "a1b100c",
/// `=TEXTJOIN(Fe:Ma!A1,1,"a","b","c")` "a2b3c").
fn delimiters(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut crate::call::EvalServices<'_>,
) -> Step<Vec<Vec<u16>>> {
    let mut found = Vec::new();
    match a[0].core_ref() {
        _ if super::kit::is_union(&a[0]) => return fail(WorksheetErrorCode::Value),
        CoreRef::Reference(reference) => {
            for &area in reference.areas() {
                let one = [CalcValue::reference(crate::value::ReferenceLike::area(
                    area,
                ))];
                for value in &grid(site, &one, 0, sv)?.cells {
                    found.push(cell_text(site, 0, value)?);
                }
            }
        }
        CoreRef::Array(_) => {
            for value in &cells(site, a, 0, sv)?.cells {
                found.push(cell_text(site, 0, value)?);
            }
        }
        _ => found.push(text_arg(site, a, 0)?.utf16_code_units().to_vec()),
    }
    Ok(found)
}

/// TEXTJOIN. The delimiter is checked for an error given as the argument, then ignore_empty is
/// read, then the texts are checked for one ([`argument_error`]); only then are the delimiter's
/// and the texts' cells read (Excel 16.0, 2026-12-16, sweep280 text/textjoin*.txt:
/// TEXTJOIN(1/0,"x","a") is #DIV/0!, TEXTJOIN(",","x",1/0) #VALUE!, TEXTJOIN(#DIV/0! in a cell,
/// #N/A in a cell,"a") #N/A).
///
/// Before each text after the first joined, the length so far with the next delimiter and that
/// text is checked against what a cell holds, #CALC! beyond it, even for an empty text that
/// ignore_empty then leaves out; a left-out text does not move the delimiters on (32,767 a's,
/// then a blank: #CALC! with "," and the text with ""; with {"",","} and two blanks the text).
fn textjoin(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut crate::call::EvalServices<'_>,
) -> Step<CalcValue> {
    if let Some(code) = direct_error(&a[0]) {
        return fail(code);
    }
    let ignore_empty = super::kit::flag(site, a, 1)?;
    argument_error(a, 2)?;
    let delimiters = delimiters(site, a, sv)?;
    let mut joined: Vec<u16> = Vec::new();
    let mut parts = 0usize;
    for index in 2..a.len() {
        let g = cells(site, a, index, sv)?;
        for value in &g.cells {
            let units = match value.core_ref() {
                CoreRef::Empty | CoreRef::Missing => Vec::new(),
                _ => cell_text(site, index, value)?,
            };
            let delimiter: &[u16] = match (parts, delimiters.len()) {
                (0, _) | (_, 0) => &[],
                (_, count) => &delimiters[(parts - 1) % count],
            };
            if joined.len() + delimiter.len() + units.len() > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
                return fail(WorksheetErrorCode::Calc);
            }
            if ignore_empty && units.is_empty() {
                continue;
            }
            joined.extend_from_slice(delimiter);
            joined.extend_from_slice(&units);
            parts += 1;
        }
    }
    Ok(CalcValue::text(ExcelText::from_utf16_code_units(joined)))
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 char_fn |s, a, sv| {
        let n = num(s, a, 0)?;
        out_text(k::char_from_number(n))
    }
    2 code_fn |s, a, sv| {
        let text = text_arg(s, a, 0)?;
        out(s, k::code_of_text(&text))
    }
    3 unichar_fn |s, a, sv| {
        let n = num(s, a, 0)?;
        out_text(k::unichar(n))
    }
    4 unicode_fn |s, a, sv| {
        let text = text_arg(s, a, 0)?;
        out(s, k::unicode(&text))
    }
    5 len_fn |s, a, sv| {
        let text = text_arg(s, a, 0)?;
        let count = if count_surrogate_pairs(s)? {
            k::len_character_count(&text)
        } else {
            text.len_utf16_code_units()
        };
        s.number(count as f64)
    }
    6 left_fn |s, a, sv| { left(s, a) }
    7 right_fn |s, a, sv| { right(s, a) }
    8 mid_fn |s, a, sv| { mid(s, a, false) }
    9 lenb_fn |s, a, sv| {
        single_byte(s)?;
        let text = text_arg(s, a, 0)?;
        s.number(text.len_utf16_code_units() as f64)
    }
    10 leftb_fn |s, a, sv| { single_byte(s)?; left(s, a) }
    11 rightb_fn |s, a, sv| { single_byte(s)?; right(s, a) }
    12 midb_fn |s, a, sv| { single_byte(s)?; mid(s, a, true) }
    13 upper_fn |s, a, sv| { cased(s, a, k::upper) }
    14 lower_fn |s, a, sv| { cased(s, a, k::lower) }
    15 proper_fn |s, a, sv| { cased(s, a, k::proper) }
    16 trim_fn |s, a, sv| {
        let text = text_arg(s, a, 0)?;
        Ok(CalcValue::text(k::trim_ascii_spaces(&text)))
    }
    17 clean_fn |s, a, sv| {
        let text = text_arg(s, a, 0)?;
        Ok(CalcValue::text(k::clean(&text)))
    }
    18 rept_fn |s, a, sv| {
        let text = text_arg(s, a, 0)?;
        let n = num(s, a, 1)?;
        out_text(k::rept(&text, n))
    }
    19 exact_fn |s, a, sv| {
        let left = text_arg(s, a, 0)?;
        let right = text_arg(s, a, 1)?;
        Ok(CalcValue::logical(left.utf16_code_units() == right.utf16_code_units()))
    }
    20 find_fn |s, a, sv| { find(s, a, false) }
    21 findb_fn |s, a, sv| { single_byte(s)?; find(s, a, true) }
    22 search_fn |s, a, sv| { search(s, a, false) }
    23 searchb_fn |s, a, sv| { single_byte(s)?; search(s, a, true) }
    24 replace_fn |s, a, sv| {
        replace(s, a, false)
    }
    25 replaceb_fn |s, a, sv| {
        single_byte(s)?;
        replace(s, a, true)
    }
    26 substitute_fn |s, a, sv| {
        let text = text_arg(s, a, 0)?;
        let old = text_arg(s, a, 1)?;
        let new = text_arg(s, a, 2)?;
        let instance = match a.get(3) {
            None => None,
            Some(value) if value.is_missing() => None,
            Some(_) => {
                let n = num_without_logical(s, a, 3)?;
                // Excel rejects the 20 binary64 predecessors of i32::MAX as well as the limit.
                const FIRST_INVALID_INSTANCE: f64 = f64::from_bits((i32::MAX as f64).to_bits() - 20);
                if n >= FIRST_INVALID_INSTANCE {
                    return fail(WorksheetErrorCode::Value);
                }
                Some(k::positive(k::date_integer_floor(n)).map_err(Exit::Error)?)
            }
        };
        capped(k::substitute(&text, &old, &new, instance), WorksheetErrorCode::Value)
    }
    27 t_fn |s, a, sv| { super::information::each(s, &a[0], sv, t_of) }
    28 concatenate_fn |s, a, sv| { concatenate(s, a) }
    29 concat_fn |s, a, sv| { concat(s, a, sv) }
    30 textjoin_fn |s, a, sv| {
        textjoin(s, a, sv)
    }
}
