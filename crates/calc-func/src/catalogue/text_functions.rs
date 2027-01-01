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
//! A text result longer than a cell holds is #VALUE! for REPT, LEFT, RIGHT, LEFTB, RIGHTB and
//! MIDB (not MID), and #CALC! for CONCAT, CONCATENATE and TEXTJOIN (OxFunc's rule). The casing
//! functions (UPPER, LOWER, PROPER) read
//! characters, an unpaired surrogate passed through as it is.

use crate::call::EvalServices;
use super::kit::{HeldCells, fail, held_cells, num, out, out_text, reject_logical, text_arg};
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
/// The text of argument `index` for a function that reads at most `limit` UTF-16 code units: a
/// longer text is #VALUE!. UPPER, LOWER, PROPER, TRIM and CLEAN read what a cell holds, 32,767
/// units (one computed longer, as REGEXREPLACE can give, is #VALUE!), and CODE and UNICODE 255,
/// while LEN, LEFT, RIGHT, MID, FIND, SEARCH, EXACT and T read a longer text (Excel 16.0.20625,
/// 2026-12-17, sweep280 text/r5 long.txt, longfresh.txt, follow.txt and follow2.txt: of 32,768
/// b's LEN(UPPER(..)), LEN(LOWER(..)) and LEN(PROPER(..)) are #VALUE!, of 32,767 they and TRIM and
/// CLEAN give 32,767; CODE and UNICODE of 255 a's are 97 and of 256 #VALUE!; of 40,000 b's LEN is
/// 40,000 and LEN(MID(.., 39990, 20)) 11).
fn text_within(site: &Site<'_>, a: &[CalcValue], index: usize, limit: usize) -> Step<ExcelText> {
    let text = text_arg(site, a, index)?;
    if text.len_utf16_code_units() > limit {
        return fail(WorksheetErrorCode::Value);
    }
    Ok(text)
}

/// The text a cell holds at most ([`text_within`]).
fn cell_sized_text(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<ExcelText> {
    text_within(site, a, index, EXCEL_TEXT_MAX_UTF16_CODE_UNITS)
}

/// A text result of a casing kernel. An unpaired surrogate passes through unchanged and is no
/// letter (Excel 16.0, 2026-12-16, sweep280 text/casing.txt: UPPER, LOWER and PROPER of a lone
/// high or low surrogate give it back; PROPER of a, a high surrogate, b capitalizes the b; LOWER
/// of Σ and a high surrogate is σ).
fn cased(site: &Site<'_>, a: &[CalcValue], kernel: fn(&ExcelText) -> ExcelText) -> Step<CalcValue> {
    let text = cell_sized_text(site, a, 0)?;
    Ok(CalcValue::text(kernel(&text)))
}

/// The byte functions (LENB, LEFTB, RIGHTB, MIDB, FINDB, SEARCHB, REPLACEB) count as their
/// character twins do (Excel 16.0.20527 under en-ZA, the catalogue's sheet dczsn3_bytes; 16.0.20729
/// under ja-JP with a system code page of another language). With a double-byte system code page a
/// double-byte character counts as two bytes, and under the ja-JP, ko-KR and zh-CN profiles this
/// host doesn't say which page it has: there only ASCII text is read, which counts the same under
/// both (dc-nq3s7).
fn single_byte(site: &Site<'_>, a: &[CalcValue]) -> Step<()> {
    match site.environment().and_then(|e| e.profile.as_ref()) {
        Some(p)
            if matches!(p.id, LocaleId::JaJp | LocaleId::KoKr | LocaleId::ZhCn | LocaleId::ZhTw)
                && (0..a.len()).any(|at| {
                    text_arg(site, a, at).is_ok_and(|text| text.utf16_code_units().iter().any(|&unit| unit >= 0x80))
                }) =>
        {
            Err(site.not_modelled(None))
        }
        _ => Ok(()),
    }
}

/// The optional count of LEFT, RIGHT, LEFTB and RIGHTB: 1 when the call does not reach it, and
/// `None` for a number past Excel's largest, of either sign. No comparison holds for that number,
/// so it passes the count's checks (below 0 is #VALUE!, the text's length or more takes the whole
/// text) and only then becomes a whole number, the most negative one, which as a count is 2^31:
/// LEFT takes that many characters from the start, so all of them, and RIGHT, which starts that
/// many before the end, starts past the end and takes none (Excel 16.0.20625, sweep280
/// whole/w1-text and w2-probe: `=LEFT("abc",E1)` and `=LEFTB("abc",E1)` are "abc",
/// `=RIGHT("abc",E1)` and `=RIGHTB("abc",E2)` "", while `=LEFT("abc",-1E+300)` is #VALUE! and
/// `=RIGHT("abc",2147483648)` "abc").
fn side_count(site: &Site<'_>, a: &[CalcValue]) -> Step<Option<usize>> {
    if a.len() < 2 {
        return Ok(Some(1));
    }
    if a[1].is_excel_overflow() {
        return Ok(None);
    }
    let n = num(site, a, 1)?;
    k::nonnegative_count(n, true).map(Some).map_err(Exit::Error)
}

/// The count 2^31 that a number past Excel's largest becomes ([`side_count`]).
const UNORDERED_COUNT: usize = 1 << 31;

/// A piece of a text taken by LEFT, RIGHT, LEFTB, RIGHTB or MIDB: one longer than a cell holds,
/// 32,767 UTF-16 units, is #VALUE!, whatever the text it was taken from; MID's piece is not
/// checked. Excel 16.0.20625, 2026-12-20, sweep280 text/round17 lt1.txt and rp1.txt, of a text of
/// 40,000 units REGEXREPLACE builds: LEFT, RIGHT, LEFTB and RIGHTB of 32,767 units give 32,767 and
/// of 32,768 or 40,000 #VALUE!; of 16,384 emoji (32,768 units) LEFT, RIGHT and LEFTB of 16,384
/// #VALUE! and LEFT of 16,383 16,383; MIDB(.., 5000, 32768) #VALUE! and MIDB(.., 39000, 32768)
/// 1,001; MID(.., 1, 40000) 40,000; LEFT of a 32,767-unit cell's text by 40,000 32,767 (and cfr2
/// S25: `=LEN(LEFT(REGEXREPLACE(REPT("a",20000),"a","bb"),35000))` and the same of RIGHT #VALUE!).
fn piece(text: ExcelText) -> Step<CalcValue> {
    if text.len_utf16_code_units() > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
        return fail(WorksheetErrorCode::Value);
    }
    Ok(CalcValue::text(text))
}

/// The text functions take only text on a sheet with the Lotus evaluation option, as `&` does: a number
/// or logical is #VALUE! (Excel 16.0.20625, ww35 `tev1b-matrix-live.tsv` and 16.0.20625.20232, 2026-12-24: LEN, LEFT, RIGHT,
/// MID, UPPER, LOWER, PROPER, TRIM, CLEAN, FIND's and SEARCH's second argument, SUBSTITUTE, REPLACE, REPT, EXACT,
/// CONCATENATE and CODE over 46000, and `LEN(TRUE)`; TEXT, TEXTJOIN and CONCAT write a number as ever).
fn lotus_text(a: &[CalcValue], services: &EvalServices<'_>) -> Step<()> {
    if services.lotus_evaluation() && a.iter().any(|value| matches!(value.core_ref(), CoreRef::Number(_) | CoreRef::Logical(_))) {
        return Err(Exit::Error(WorksheetErrorCode::Value));
    }
    Ok(())
}

fn left(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    let count = side_count(site, a)?.unwrap_or(UNORDERED_COUNT);
    piece(k::take_left(&text, count))
}

fn right(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    piece(match side_count(site, a)? {
        Some(count) => k::take_right(&text, count),
        None => ExcelText::from_utf16_code_units(Vec::new()),
    })
}

/// Version 1 MID and every MIDB count UTF-16 units (dc-fl2 records individual surrogate halves).
/// Version 2 MID counts each valid surrogate pair once.
fn mid(site: &Site<'_>, a: &[CalcValue], bytes: bool) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    let start = site.whole_number_argument(1, &a[1])?;
    let count = site.whole_number_argument(2, &a[2])?;
    // MIDB admits a start only up to the signed 32-bit bound (live Excel, dc-j9k.362); MID reads one past it.
    if bytes && start >= 2147483648.0 {
        return Err(Exit::Error(WorksheetErrorCode::Value));
    }
    let start = k::mid_start(start).map_err(Exit::Error)?;
    // MID alone takes a count past the double range below zero as every character from its start
    // (Excel 16.0.20625, dc-6tn5f, A2 = ROUND(-8E+307*2,-308): MID("abc",2,A2) is "bc" and
    // MID("abc",4,A2) "", while MID("abc",1,-5), MID("abc",1,-1E+300), MIDB("abc",2,A2) and
    // MID("abc",1,ROUND(8E+307*2,-308)) are #VALUE!).
    let count = if !bytes && a[2].is_excel_overflow() && a[2].as_number().is_some_and(f64::is_sign_negative) {
        usize::MAX
    } else {
        k::nonnegative_count(count, false).map_err(Exit::Error)?
    };
    let taken = k::take_mid(&text, start, count, !bytes && count_surrogate_pairs(site)?);
    if bytes {
        piece(taken)
    } else {
        Ok(CalcValue::text(taken))
    }
}

/// The optional start of FIND and SEARCH: 1 when the call does not reach it, while one left empty
/// is 0 and so #VALUE! (Excel 16.0.20625: `=FIND("b","abc",)` and `=SEARCH("b","abc",)`).
fn start(site: &Site<'_>, a: &[CalcValue]) -> Step<usize> {
    match a.get(2) {
        None => Ok(1),
        Some(_) => {
            let n = site.whole_number_argument(2, &a[2])?;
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
    let start = site.whole_number_argument(1, &a[1])?;
    let count = site.whole_number_argument(2, &a[2])?;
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

/// The cells an argument of CONCAT or TEXTJOIN gives, in row-major order, as they are held
/// ([`held_cells`]): a reference's cells, however many, an array's elements, or the argument
/// itself. A union of areas is #VALUE!, as a TEXTJOIN delimiter too (Excel 16.0, sweep280 grid:
/// CONCAT((A1:A2,B1:B3)), TEXTJOIN(", ",TRUE,(A1:A2,B1:B3)) and TEXTJOIN((A1:A2,B1:B3),TRUE,
/// {"a";"b"})). A 3-D reference never reaches here: CONCAT's and TEXTJOIN's texts are places that
/// spread one (calc-catalogue `three_d`), so the call is given one argument per sheet, in sheet
/// order (calc-fml compile.rs `three_d_argument`; Excel 16.0.20430, 2026-10-25, dc-10y, sheets Ja,
/// Fe and Ma holding 1, 2, 3 in A1: `=CONCAT(Ja:Ma!A1)` "123", `=TEXTJOIN(",",TRUE,Ja:Ma!A1)`
/// "1,2,3"; calc-fml acceptance l3.rs). Only TEXTJOIN's delimiter takes one whole ([`delimiters`]).
fn cells(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut crate::call::EvalServices<'_>,
) -> Step<HeldCells> {
    if super::kit::is_union(&a[index]) {
        return fail(WorksheetErrorCode::Value);
    }
    held_cells(site, a, index, sv)
}

/// One cell's text for CONCAT and TEXTJOIN. A function value is #VALUE! through coerce::text
/// (dc-effu3: CONCAT(RATE) is #VALUE!), and so is a cell that holds an array, as a GROUPBY result's
/// cells can (r14 lam2: CONCAT("a",GROUPBY(k,v,LAMBDA(x,{5,1}),0,0),"b") and TEXTJOIN(",",TRUE,..)
/// are #VALUE!, as with LAMBDA(x,B1:B2); an argument error comes first, as CONCAT(..,1/0) is #DIV/0!).
fn cell_text(site: &Site<'_>, index: usize, value: &CalcValue) -> Step<Vec<u16>> {
    if value.callable_value().is_none() && matches!(value.core_ref(), CoreRef::Array(_) | CoreRef::Reference(_)) {
        return fail(WorksheetErrorCode::Value);
    }
    Ok(site.text(index, value)?.into_owned())
}

/// CONCAT and TEXTJOIN prepare their arguments in order before reading any reference or array: an
/// error given as an argument is the result, ahead of an error in a cell and of a result too long
/// (Excel 16.0, 2026-12-16, sweep280 text/textjoin3.txt: CONCAT(A8,1/0) is #DIV/0! with #N/A in A8,
/// CONCAT of 32,767 a's, "b" and NA() #N/A, while CONCAT of 32,767 a's, "b" and a cell holding #N/A
/// is #CALC!). A LAMBDA is no error there; its text is #VALUE! where it is read (dc-effu3; sweep280
/// grid: TEXTJOIN(LAMBDA(x,x),TRUE,{"a";"b"}) is #VALUE!).
fn argument_errors(a: &[CalcValue]) -> Step<()> {
    a.iter().try_for_each(super::kit::scalar_error)
}

fn concat(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut crate::call::EvalServices<'_>,
) -> Step<CalcValue> {
    argument_errors(a)?;
    let mut joined: Vec<u16> = Vec::new();
    for index in 0..a.len() {
        // A blank cell adds nothing.
        for (_, value) in &cells(site, a, index, sv)?.cells {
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
        // An element that holds a group array is read as its first element, as TYPE types it
        // (sweep280 text/r10 group1.txt: T(GROUPBY(k,{"x";"y";"z"},LAMBDA(x,x),0,0)) writes x for
        // the group x, y, and empty text for the group 1, "y"; T(TAKE(..,1,-1)) is x; money r11
        // OV1: `=T(GROUPBY({"a";"a";"b"},{"x";"y";"z"},LAMBDA(x,x),0,0))` spills a, x; b, z).
        CoreRef::Array(group) => t_of(site, group.get(0, 0).expect("a non-empty array"), services),
        CoreRef::Text(text) if text.len_utf16_code_units() <= 255 => Ok(value),
        CoreRef::Text(_) if !from_cell => fail(WorksheetErrorCode::Value),
        CoreRef::Error(code) => fail(code),
        CoreRef::Text(_) | CoreRef::Number(_) | CoreRef::Logical(_) | CoreRef::Empty | CoreRef::Missing => {
            Ok(CalcValue::text(ExcelText::from_utf16_code_units(Vec::new())))
        }
        CoreRef::Reference(_) => Err(site.not_modelled(Some(0))),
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
/// order and again from the first (Microsoft's TEXTJOIN page: a range of delimiters); a blank cell
/// is an empty delimiter. A reference of several areas (a 3-D reference) gives the cells of each
/// area in its order (Excel 16.0.20430, 2026-10-25, dc-6au, sheets Ja, Fe and Ma holding 1, 2, 3 in
/// A1 and 100, 200, 300 in A2: `=TEXTJOIN(Ja:Ma!A1,1,"a","b")` "a1b", `=TEXTJOIN(Ja:Ma!A1:A2,1,
/// "a","b","c")` "a1b100c", `=TEXTJOIN(Fe:Ma!A1,1,"a","b","c")` "a2b3c"). Every held cell is read
/// first, an error in one the result whether or not it is used.
struct Delimiters {
    count: u64,
    /// The held cells' texts by place, ascending.
    texts: Vec<(u64, Vec<u16>)>,
}

impl Delimiters {
    /// The delimiter before the text joined after `parts` others.
    fn before(&self, parts: usize) -> &[u16] {
        if parts == 0 || self.count == 0 {
            return &[];
        }
        let place = (parts as u64 - 1) % self.count;
        match self.texts.binary_search_by_key(&place, |(at, _)| *at) {
            Ok(found) => &self.texts[found].1,
            Err(_) => &[],
        }
    }

    fn all_empty(&self) -> bool {
        self.texts.iter().all(|(_, text)| text.is_empty())
    }
}

fn delimiters(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut crate::call::EvalServices<'_>,
) -> Step<Delimiters> {
    let mut found = Delimiters { count: 0, texts: Vec::new() };
    let add = |found: &mut Delimiters, held: HeldCells| -> Step<()> {
        for (at, value) in &held.cells {
            found.texts.push((found.count + at, cell_text(site, 0, value)?));
        }
        found.count += held.count;
        Ok(())
    };
    match a[0].core_ref() {
        _ if super::kit::is_union(&a[0]) => return fail(WorksheetErrorCode::Value),
        CoreRef::Reference(reference) => {
            for &area in reference.areas() {
                let one = [CalcValue::reference(crate::value::ReferenceLike::area(area))];
                add(&mut found, held_cells(site, &one, 0, sv)?)?;
            }
        }
        CoreRef::Array(_) => add(&mut found, cells(site, a, 0, sv)?)?,
        _ => {
            found.texts.push((0, text_arg(site, a, 0)?.utf16_code_units().to_vec()));
            found.count = 1;
        }
    }
    Ok(found)
}

/// TEXTJOIN. The delimiter is checked for an error given as the argument, then ignore_empty is
/// read, then the texts are checked for one ([`argument_errors`]); only then are the delimiter's
/// and the texts' cells read (Excel 16.0, 2026-12-16, sweep280 text/textjoin*.txt:
/// TEXTJOIN(1/0,"x","a") is #DIV/0!, TEXTJOIN(",","x",1/0) #VALUE!, TEXTJOIN(#DIV/0! in a cell,
/// #N/A in a cell,"a") #N/A).
///
/// Before each text after the first is read, the length so far with the next delimiter is checked
/// against what a cell holds, and again once the text is added: #CALC! beyond it, even for an empty
/// text that ignore_empty then leaves out or a cell whose error would follow (TEXTJOIN(",",TRUE,
/// 32,767 a's, a blank) and TEXTJOIN(",",TRUE, 32,767 a's, #DIV/0! in a cell) are #CALC!, with ""
/// as the delimiter #DIV/0!; text/neon-6ecb4ee1e.txt). A left-out text does not move the delimiters
/// on (with {"",","} and two blanks the text).
fn textjoin(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut crate::call::EvalServices<'_>,
) -> Step<CalcValue> {
    super::kit::scalar_error(&a[0])?;
    // Nothing between the commas is TRUE, its default (Excel 16.0.20729: `=TEXTJOIN(",",,A1:C1)` leaves a blank
    // B1 out); a blank cell is FALSE.
    let ignore_empty = a[1].is_missing() || super::kit::flag(site, a, 1)?;
    argument_errors(&a[2..])?;
    let delimiters = delimiters(site, a, sv)?;
    let mut joined: Vec<u16> = Vec::new();
    let mut parts = 0usize;
    let room = |joined: &Vec<u16>, more: usize| -> Step<()> {
        if joined.len() + more > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
            return fail(WorksheetErrorCode::Calc);
        }
        Ok(())
    };
    for index in 2..a.len() {
        let held = cells(site, a, index, sv)?;
        let mut next = 0u64;
        let ends = held.cells.iter().map(|(at, value)| (*at, Some(value)));
        for (at, value) in ends.chain(std::iter::once((held.count, None))) {
            // The blank cells before this one: each is an empty text.
            let blanks = at - next;
            if blanks > 0 && ignore_empty {
                room(&joined, delimiters.before(parts).len())?;
            } else if blanks > 0 && delimiters.all_empty() {
                parts += blanks as usize;
            } else {
                for _ in 0..blanks {
                    let delimiter = delimiters.before(parts);
                    room(&joined, delimiter.len())?;
                    joined.extend_from_slice(delimiter);
                    parts += 1;
                }
            }
            let Some(value) = value else { break };
            next = at + 1;
            let delimiter = delimiters.before(parts);
            room(&joined, delimiter.len())?;
            let units = match value.core_ref() {
                CoreRef::Empty | CoreRef::Missing => Vec::new(),
                _ => cell_text(site, index, value)?,
            };
            room(&joined, delimiter.len() + units.len())?;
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
        let n = s.whole_number_argument(0, &a[0])?;
        out_text(k::char_from_number(n))
    }
    2 code_fn |s, a, sv| {
        lotus_text(&a[..1], sv)?;
        let text = text_within(s, a, 0, 255)?;
        out(s, k::code_of_text(&text))
    }
    3 unichar_fn |s, a, sv| {
        let n = s.whole_number_argument(0, &a[0])?;
        out_text(k::unichar(n))
    }
    4 unicode_fn |s, a, sv| {
        let text = text_within(s, a, 0, 255)?;
        out(s, k::unicode(&text))
    }
    5 len_fn |s, a, sv| {
        lotus_text(&a[..1], sv)?;
        let text = text_arg(s, a, 0)?;
        let count = if count_surrogate_pairs(s)? {
            k::len_character_count(&text)
        } else {
            text.len_utf16_code_units()
        };
        s.number(count as f64)
    }
    6 left_fn |s, a, sv| { lotus_text(&a[..1], sv)?; left(s, a) }
    7 right_fn |s, a, sv| { lotus_text(&a[..1], sv)?; right(s, a) }
    8 mid_fn |s, a, sv| { lotus_text(&a[..1], sv)?; mid(s, a, false) }
    9 lenb_fn |s, a, sv| {
        single_byte(s, a)?;
        let text = text_arg(s, a, 0)?;
        s.number(text.len_utf16_code_units() as f64)
    }
    10 leftb_fn |s, a, sv| { single_byte(s, a)?; left(s, a) }
    11 rightb_fn |s, a, sv| { single_byte(s, a)?; right(s, a) }
    12 midb_fn |s, a, sv| { single_byte(s, a)?; mid(s, a, true) }
    13 upper_fn |s, a, sv| { lotus_text(&a[..1], sv)?; cased(s, a, k::upper) }
    14 lower_fn |s, a, sv| { lotus_text(&a[..1], sv)?; cased(s, a, k::lower) }
    15 proper_fn |s, a, sv| { lotus_text(&a[..1], sv)?; cased(s, a, k::proper) }
    16 trim_fn |s, a, sv| {
        lotus_text(&a[..1], sv)?;
        let text = cell_sized_text(s, a, 0)?;
        Ok(CalcValue::text(k::trim_ascii_spaces(&text)))
    }
    17 clean_fn |s, a, sv| {
        lotus_text(&a[..1], sv)?;
        let text = cell_sized_text(s, a, 0)?;
        Ok(CalcValue::text(k::clean(&text)))
    }
    18 rept_fn |s, a, sv| {
        lotus_text(&a[..1], sv)?;
        let text = text_arg(s, a, 0)?;
        // A number past Excel's largest is the most negative whole number, so #VALUE! (Excel
        // 16.0.20625, cfr2 N08: `=REPT("a",-E1)`).
        let n = s.whole_number_argument(1, &a[1])?;
        out_text(k::rept(&text, n))
    }
    19 exact_fn |s, a, sv| {
        lotus_text(&a[..2], sv)?;
        let left = text_arg(s, a, 0)?;
        let right = text_arg(s, a, 1)?;
        Ok(CalcValue::logical(left.utf16_code_units() == right.utf16_code_units()))
    }
    20 find_fn |s, a, sv| { lotus_text(&a[..2], sv)?; find(s, a, false) }
    21 findb_fn |s, a, sv| { single_byte(s, a)?; find(s, a, true) }
    22 search_fn |s, a, sv| { lotus_text(&a[..2], sv)?; search(s, a, false) }
    23 searchb_fn |s, a, sv| { single_byte(s, a)?; search(s, a, true) }
    24 replace_fn |s, a, sv| {
        lotus_text(&a[..1], sv)?;
        replace(s, a, false)
    }
    25 replaceb_fn |s, a, sv| {
        single_byte(s, a)?;
        replace(s, a, true)
    }
    26 substitute_fn |s, a, sv| {
        lotus_text(&a[..1], sv)?;
        let text = text_arg(s, a, 0)?;
        let old = text_arg(s, a, 1)?;
        let new = text_arg(s, a, 2)?;
        let instance = match a.get(3) {
            None => None,
            // Left empty it is 0, so #VALUE! (Excel 16.0.20625: `=SUBSTITUTE("aaa","a","b",)`).
            Some(_) => {
                reject_logical(&a[3])?;
                let n = s.whole_number_argument(3, &a[3])?;
                // An instance that is not below 2^31 - 1 as the worksheet compares numbers (to 15
                // digits) is #VALUE! (Excel 16.0.20625, 2026-12-19, sweep280 text/r10 subst1.txt:
                // 2147483647 less 20 times 2^-22 is #VALUE! and equals 2147483647, less 21 times it
                // is neither; 2147483646.9999951 and 2147483646.5 are instances).
                if super::comparison::numbers(s, n, f64::from(i32::MAX))? != std::cmp::Ordering::Less {
                    return fail(WorksheetErrorCode::Value);
                }
                Some(k::positive(k::date_integer_floor(n)).map_err(Exit::Error)?)
            }
        };
        Ok(CalcValue::text(k::substitute(&text, &old, &new, instance).map_err(Exit::Error)?))
    }
    // Over a group array taken out of its cell (boxed) T runs once per element and gives an array
    // with no one value, #VALUE! as the formula's result, as N does (information::each; sweep280
    // text/r10 chars1.txt: T(INDEX(GROUPBY(..,LAMBDA(x,x),0,0),1,2)) is #VALUE! for a group of one
    // or two texts; whole r10 tn1: TYPE of it 64, ROWS 2, ISTEXT and ISERR of it #VALUE!).
    27 t_fn |s, a, sv| { super::information::each(s, &a[0], sv, t_of) }
    28 concatenate_fn |s, a, sv| { lotus_text(a, sv)?; concatenate(s, a) }
    29 concat_fn |s, a, sv| { concat(s, a, sv) }
    30 textjoin_fn |s, a, sv| {
        textjoin(s, a, sv)
    }
}
