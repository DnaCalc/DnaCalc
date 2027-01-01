//! The text functions that read or write number formats, dates and other text forms, ported from
//! OxFunc (functions/ at 6fca3518): value_fn.rs, text_fn.rs, fixed_fn.rs, dollar_fn.rs,
//! number_regex_translate_family.rs, valuetotext_fn.rs, array_text_split_family.rs,
//! text_delim_family.rs, text_compat_locale_family.rs (ASC and DBCS; JIS is held as absent from Excel on
//! Windows), web_text_xml_family.rs and hyperlink_fn.rs. A call whose result is not modelled is refused as not modelled.

use super::kit::{Read, fail, flag, given, grid, num_as_stored, num_with_subnormal, read, read_given, read_opt, text_arg};
use crate::call::EvalServices;
use crate::coerce::{self, Numeric, Stop};
use crate::format::{self, Failure};
use crate::kernel::{Exit, Site, Step};
use crate::locale::LocaleId;
use crate::locale::{CalcEnvironment, FormatProfile};
use crate::ported::text_kernels as tk;
use crate::ported::text_more::{self as k, Delimited, Side};
use crate::value::{ArrayShape, CalcArray, EXCEL_TEXT_MAX_UTF16_CODE_UNITS, ExcelText};
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};
use crate::value_text::{self, MAX_READER_TEXT, ReadContext, Reading, Unread};

use calc_catalogue::ported::text_format::{CODE, ENTRIES as DECLARATIONS};

/// Text argument `index` read as VALUE reads it under the call's locale profile
/// ([`crate::value_text`]): #VALUE! for text the grammar does not read and for a value that is
/// not text; an error is the result; refused where reading needs a profile the call lacks
/// ([`read_text`]).
pub(super) fn read_value(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<Reading> {
    read_argument(site, a, index, false)
}

/// The text argument of DATEVALUE and TIMEVALUE: [`read_value`] with a date read before a number.
pub(super) fn read_date(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<Reading> {
    read_argument(site, a, index, true)
}

fn read_argument(site: &Site<'_>, a: &[CalcValue], index: usize, dates_first: bool) -> Step<Reading> {
    match a[index].core_ref() {
        CoreRef::Text(text) => {
            // DATEVALUE and TIMEVALUE share VALUE's limit, including
            // spaces around the date or between fields (Excel 20625).
            if text.len_utf16_code_units() > MAX_READER_TEXT {
                return fail(WorksheetErrorCode::Value);
            }
            read_text(site, text.utf16_code_units(), Some(index), dates_first)?
                .ok_or(Exit::Error(WorksheetErrorCode::Value))
        }
        CoreRef::Error(code) => fail(code),
        // A LAMBDA or function value is #VALUE! as any other value that is not text.
        _ => fail(WorksheetErrorCode::Value),
    }
}

/// Text read as VALUE reads it ([`crate::value_text`]), `None` for text the grammar does not read.
/// Empty text and ASCII words without digits are no number, date or time under any locale and need
/// no profile (a blank cell is distinct); other text is read under the call's locale profile, else
/// under the host's separators alone, where the reader refuses what needs the host's culture, and is
/// refused (at `argument`) without either.
fn read_text(
    site: &Site<'_>,
    units: &[u16],
    argument: Option<usize>,
    dates_first: bool,
) -> Step<Option<Reading>> {
    if units.iter().all(|&unit| {
        unit == u16::from(b' ')
            || (u16::from(b'A')..=u16::from(b'Z')).contains(&unit)
            || (u16::from(b'a')..=u16::from(b'z')).contains(&unit)
    }) {
        return Ok(None);
    }
    let environment = site.environment().ok_or_else(|| site.not_modelled(None))?;
    let (date_system, now) = (environment.date_system, environment.now);
    let mut context = match environment.profile.as_ref() {
        Some(profile) => ReadContext::new(profile, date_system, now),
        None => site
            .number_separators()
            .and_then(|(decimal, group)| ReadContext::separators(decimal, group, date_system, now))
            .ok_or_else(|| site.not_modelled(None))?,
    };
    context.dates_first = dates_first;
    match value_text::read(units, &context) {
        Ok(reading) => Ok(Some(reading)),
        Err(Unread::Rejected) => Ok(None),
        Err(Unread::NotModelled) => Err(site.not_modelled(argument)),
    }
}

/// VALUE: a number as it is, one below the normal range or a NaN a cell holds too (Excel 16.0.20625,
/// 2026-12-17, cfr2 02-reading-text-as-numbers: VALUE(2^-1022*1.5-2^-1022) is 2^-1023, VALUE of
/// its negation -2^-1023, VALUE(2^-1022*(1+2^-52)-2^-1022) 2^-1074, VALUE of the NaN
/// ROUND(2^1023*(2-2^-52),-307) gives that NaN), a blank as 0, a logical #VALUE!, text read as
/// number text, a date or a time.
/// On a sheet with the Lotus evaluation option a logical is 1 or 0 and empty text 0 (Excel 16.0.20625, ww35
/// `tev1-matrix-live.tsv`).
fn value(site: &Site<'_>, a: &[CalcValue], lotus: bool) -> Step<CalcValue> {
    match a[0].core_ref() {
        CoreRef::Logical(b) if lotus => Ok(CalcValue::number(if b { 1.0 } else { 0.0 })),
        CoreRef::Text(text) if lotus && text.utf16_code_units().is_empty() => Ok(CalcValue::number(0.0)),
        CoreRef::Number(n) if n == 0.0 => Ok(CalcValue::number(0.0)),
        CoreRef::Number(_) => Ok(a[0].clone()),
        CoreRef::Empty | CoreRef::Missing => Ok(CalcValue::number(0.0)),
        CoreRef::Logical(_) => fail(WorksheetErrorCode::Value),
        CoreRef::Text(_) => {
            // Plain decimal text, where its point (if any) is the host's decimal point.
            if let Ok(Numeric::Decimal(decimal)) = site.plain_number(&a[0]) {
                return site.number(site.argument(0, decimal.nearest())?);
            }
            let reading = read_value(site, a, 0)?;
            site.number(reading.value())
        }
        _ => read_value(site, a, 0).and_then(|reading| site.number(reading.value())),
    }
}

/// The call's environment and its locale profile, or the refusal of a call without them.
fn profile<'a>(site: &'a Site<'_>) -> Step<(&'a CalcEnvironment, &'a FormatProfile)> {
    let environment = site.environment().ok_or_else(|| site.not_modelled(None))?;
    let profile = environment
        .profile
        .as_ref()
        .ok_or_else(|| site.not_modelled(None))?;
    Ok((environment, profile))
}

fn rendered(site: &Site<'_>, result: Result<String, Failure>) -> Step<CalcValue> {
    match result {
        Ok(text) => {
            // Excel TEXT, FIXED, and DOLLAR reject formatted outputs exceeding
            // 255 UTF-16 code units with `#VALUE!` (dc-ztvv.26.14 / cb28 S1f/S2d/S3c).
            if text.encode_utf16().count() > format::TEXT_OUTPUT_LIMIT {
                return fail(WorksheetErrorCode::Value);
            }
            Ok(crate::catalogue::kit::text_value(&text))
        }
        Err(Failure::Value) => fail(WorksheetErrorCode::Value),
        Err(Failure::NotModelled) => Err(site.not_modelled(None)),
    }
}

/// TEXT: a number (or text that reads as one) rendered with the code, other text through the
/// code's text section.
fn region_code<'a>(profile: &FormatProfile, code: &'a str) -> Step<std::borrow::Cow<'a, str>> {
    format::invariant_code(profile, code).map_err(|_| Exit::Error(WorksheetErrorCode::Value))
}

fn text(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    // Excel propagates argument errors before trying to interpret a format. A logical
    // format is invalid even when the workbook's locale is unavailable.
    for value in a {
        if let CoreRef::Error(code) = value.core_ref() {
            return fail(code);
        }
    }
    if matches!(a[1].core_ref(), CoreRef::Logical(_)) {
        return fail(WorksheetErrorCode::Value);
    }
    // Excel 16.0.20625.20142 (dc-ukqev): a code longer than 255 characters is #VALUE! whatever
    // it holds ("a" x 255 is the weekday name, "a" x 256 #VALUE!).
    if let CoreRef::Text(code) = a[1].core_ref()
        && code.len_utf16_code_units() > format::TEXT_OUTPUT_LIMIT
    {
        return fail(WorksheetErrorCode::Value);
    }
    if let CoreRef::Text(code) = a[1].core_ref()
        && code.utf16_code_units().iter()
            .filter(|&&unit| unit == u16::from(b'['))
            .nth(1)
            .is_some()
        && format::has_repeated_format_tag(&code.to_string_lossy())
    {
        return fail(WorksheetErrorCode::Value);
    }
    // Excel 16.0.20527: a numeric format argument has no text section, so a
    // logical value is returned as text without consulting the host locale.
    if let (CoreRef::Logical(value), CoreRef::Number(code)) =
        (a[0].core_ref(), a[1].core_ref())
    {
        if code.is_finite() {
            return Ok(crate::catalogue::kit::text_value(if value {
                "TRUE"
            } else {
                "FALSE"
            }));
        }
    }
    if let (CoreRef::Text(shown), CoreRef::Number(code)) = (a[0].core_ref(), a[1].core_ref()) {
        // Numeric format arguments contain no text section. When the shared
        // coercion already decides that this text cannot be a number, Excel
        // returns the original text without needing a format profile, under the
        // same 255-unit limit as every other result (r14 s02text: `=TEXT(REPT("a",255),0)`
        // is the text, 256 units with code 0 or 1.5 #VALUE!).
        if code.is_finite()
            && matches!(
                coerce::number(&a[0]),
                Err(Stop::Error(WorksheetErrorCode::Value))
            )
        {
            if shown.len_utf16_code_units() > format::TEXT_OUTPUT_LIMIT {
                return fail(WorksheetErrorCode::Value);
            }
            return Ok(a[0].clone());
        }
    }
    if a[0].is_excel_overflow() {
        let code = text_arg(site, a, 1)?.to_string_lossy();
        let mut fallback = crate::locale::format_profile(LocaleId::EnUs);
        if site
            .environment()
            .and_then(|e| e.profile.as_ref())
            .is_none()
            && let Some((decimal, group)) = site.number_separators()
            && let Some(custom) = fallback.with_separators(decimal, group)
        {
            fallback = custom;
        }
        let profile = site
            .environment()
            .and_then(|e| e.profile.as_ref())
            .unwrap_or(&fallback);
        return rendered(
            site,
            format::text_overflow(
                profile,
                a[0].as_number().expect("qualified overflow number"),
                &region_code(profile, &code)?,
            ),
        );
    }
    if site.environment().and_then(|e| e.profile.as_ref()).is_none() {
        return text_without_settings(site, a);
    }
    let (environment, profile) = profile(site)?;
    let code = text_arg(site, a, 1)?.to_string_lossy();
    let region_code = region_code(profile, &code);
    let number = match a[0].core_ref() {
        CoreRef::Number(_) | CoreRef::Empty | CoreRef::Missing => num_with_subnormal(site, a, 0)?,
        CoreRef::Error(code) => return fail(code),
        CoreRef::Logical(_) | CoreRef::Text(_) => {
            let as_number = if matches!(a[0].core_ref(), CoreRef::Text(_)) {
                match site.number_argument(0, &a[0]) {
                    Ok(n) => Some(n),
                    Err(Exit::Error(WorksheetErrorCode::Value)) => None,
                    Err(other) => return Err(other),
                }
            } else {
                None
            };
            match as_number {
                Some(n) => n,
                None => {
                    let shown = text_arg(site, a, 0)?.to_string_lossy();
                    return rendered(site, format::text_of_text(&shown, &region_code?, profile));
                }
            }
        }
        _ => return Err(site.not_modelled(Some(0))),
    };
    rendered(
        site,
        format::text(profile, environment.date_system, number, &region_code?),
    )
}

/// TEXT without regional settings: what the code writes reading only the separators the call
/// knows ([`format::text_without_settings`]). Plain decimal text reads as a number when the
/// decimal separator is the point; text that cannot be a number in any locale goes through the
/// text section; other text needs the host's VALUE grammar and is refused.
fn text_without_settings(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let system = site.environment().map_or(crate::locale::DateSystem::System1900, |e| e.date_system);
    let code = text_arg(site, a, 1)?.to_string_lossy();
    if format::reads_region(&code) {
        return Err(site.not_modelled(None));
    }
    let separators = site.number_separators();
    let number = |site: &Site<'_>, number: f64| rendered(site, format::text_without_settings(system, number, &code, separators));
    let text = |site: &Site<'_>, text: &str| rendered(site, format::text_of_text_without_settings(text, &code, separators));
    match a[0].core_ref() {
        CoreRef::Number(_) | CoreRef::Empty | CoreRef::Missing => number(site, num_with_subnormal(site, a, 0)?),
        CoreRef::Logical(value) => text(site, if value { "TRUE" } else { "FALSE" }),
        CoreRef::Text(shown) => match coerce::number(&a[0]) {
            Ok(Numeric::Decimal(decimal)) if separators.is_some_and(|(point, _)| point == ".") => {
                number(site, site.argument(0, decimal.nearest())?)
            }
            Err(Stop::Error(WorksheetErrorCode::Value)) => text(site, &shown.to_string_lossy()),
            _ => Err(site.not_modelled(Some(0))),
        },
        _ => Err(site.not_modelled(Some(0))),
    }
}

/// The places of FIXED and DOLLAR as they are read, by the shared tolerant integer boundary on the
/// magnitude (Excel 20527). One past Excel's largest stays as it is stored, for [`checked_places`].
fn whole_places(places: Read<1>) -> f64 {
    let [places] = places.stored();
    crate::ported::text_kernels::date_integer_floor(places.abs()).copysign(places)
}

/// The places as a whole number: above 127 #VALUE!, below -400 as -400, which writes what every
/// count from -309 down writes, the number rounded to zero (sweep280 text/r11 unread.txt:
/// `=FIXED(1.7E+308,-400)` and `=FIXED(1.7E+308,-401)` are "0"). A number past Excel's
/// largest passes both bounds, since no comparison holds for it, and only then becomes a whole
/// number, the most negative one, which is no number of places: #VALUE! (Excel 16.0.20625,
/// sweep280 whole/w1-text and w2-probe: `=FIXED(1234.5,E1)`, `=FIXED(0,E1)` and
/// `=DOLLAR(0,E2)` are #VALUE!, while `=FIXED(1234.5,-2147483648)` and `=FIXED(1234.5,-1E+300)`
/// are "0").
fn checked_places(places: f64) -> Step<i32> {
    match places {
        p if p > 127.0 => fail(WorksheetErrorCode::Value),
        p if p < -400.0 => Ok(-400),
        p if p >= -400.0 => Ok(p as i32),
        _ => fail(WorksheetErrorCode::Value),
    }
}

/// FIXED, and DOLLAR and USDOLLAR below: a number past Excel's largest cannot be written, #VALUE!
/// where other functions answer #NUM!, once every argument has been read (Excel 16.0.20625,
/// 2026-12-19, sweep280 text/r10 fixed1.txt with ROUND(8E+307*2,-308) and its negation:
/// `=FIXED(B1,1/0)`, `=FIXED(B1,2,1/0)`, `=DOLLAR(B1,1/0)` and `=USDOLLAR(B1,1/0)` are #DIV/0!,
/// `=FIXED(B2,NA())` #N/A, `=FIXED(B1,"x")` and `=FIXED(B1,2,TRUE)` #VALUE!; text/r5 textmisc.txt:
/// DOLLAR of it with 0, 2, -308 or -309 places, FIXED with 0 or -309 and USDOLLAR with -300 are
/// #VALUE!).
fn fixed(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let number = read(site, a)?;
    let places = whole_places(read_given(site, a, 1, [2.0])?);
    let no_commas = a.len() > 2 && flag(site, a, 2)?;
    let [number] = number.judged_as(WorksheetErrorCode::Value)?;
    let places = checked_places(places)?;
    let profile = site
        .environment()
        .and_then(|environment| environment.profile.as_ref());
    rendered(
        site,
        format::fixed_with_separators(profile, site.number_separators(), number, places, no_commas),
    )
}

fn dollar(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let number = read(site, a)?;
    // W111 locale-profile 00193: unlike FIXED, an explicit placeholder means zero places.
    let places = whole_places(read_opt(site, a, 1, [2.0])?);
    let [number] = number.judged_as(WorksheetErrorCode::Value)?;
    let mut negative_places = places.is_sign_negative();
    // Excel 20625 en-ZA (dc-0ufsf) keeps the minus on a rounded zero when
    // the decimal point plus the places underflows a signed 32-bit position.
    // Places bottom out at -INT_MAX. The point of 0.001 is -2, that of
    // 0.0001 is -3, so their last signed zeros are one place apart.
    // No normal binary64 has a decimal point farther left than -307.
    if number < 0.0 && places < f64::from(i32::MIN) - f64::from(f64::MIN_10_EXP) {
        let fifteen = crate::number_text::decimal(number.abs());
        let position = (places as i32).max(-i32::MAX);
        // The point is that of the 15 digits read back as a number reading stores them: below
        // the normal range they read as zero, which has no point to overflow (DBL_MIN's digits,
        // 2.22507385850720E-308, are below DBL_MIN; sweep280 text/r8 dollar-sign*.txt, kept as
        // functions-text-dollar-sign and -sign2: at -2147483647 places -2^-1022 and
        // -2.225073858507202E-308 write R0 as -5 does, -2.2250738585073E-308 and -0.001 -R0).
        let digits = fifteen.coefficient.digits();
        let read = crate::value_text::decimal(&digits, i64::from(fifteen.exponent));
        negative_places = read == Some(0.0) || position.checked_add(fifteen.magnitude() + 1).is_some();
    }
    let places = checked_places(places)?;
    let (_, profile) = profile(site)?;
    rendered(site, format::dollar(profile, number, places, negative_places))
}

/// A 0-or-1 flag argument (match modes, formats): another number is #VALUE!.
fn binary_flag(site: &Site<'_>, a: &[CalcValue], index: usize, tolerant: bool) -> Step<bool> {
    let n = flag_number(site, a, index)?;
    binary(n, tolerant)
}

/// The number a 0-or-1 flag argument reads as, `None` when the call does not give it.
fn flag_number(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<Option<f64>> {
    if !given(a, index) {
        return Ok(None);
    }
    site.whole_number_argument(index, &a[index]).map(Some)
}

/// A flag read by [`flag_number`]: false when not given, else 0 or 1 once truncated (or floored
/// with the date arguments' tolerance), any other number #VALUE!.
fn binary(n: Option<f64>, tolerant: bool) -> Step<bool> {
    let Some(n) = n else { return Ok(false) };
    if !n.is_finite() {
        return fail(WorksheetErrorCode::Value);
    }
    match if tolerant { tk::date_integer_floor(n) } else { n.trunc() } {
        0.0 => Ok(false),
        1.0 => Ok(true),
        _ => fail(WorksheetErrorCode::Value),
    }
}

/// A logical flag read as Excel reads a logical argument: any non-zero number is TRUE, while
/// numeric text such as `"0.5"` is `#VALUE!` (TEXTSPLIT's `ignore_empty`, Excel 16.0.20625,
/// ww21, dc-j9k.226; fuzz sweep dc-j9k.192-.197).
fn logical_flag(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<bool> {
    if !given(a, index) {
        return Ok(false);
    }
    flag(site, a, index)
}

/// The texts a delimiter argument gives: a single text, or each cell of an array or reference,
/// whose blank cells are empty delimiters (one stands for them all: a set of delimiters has no
/// order). A reference is read through the cells it holds, however large (Excel 16.0.20625,
/// 2026-12-16, text/neon-6ecb4ee1e.txt: TEXTBEFORE("a-b",H:L) is empty text, a blank of H:L the
/// empty delimiter). The first error a cell or element of an array or a range of several cells
/// holds comes back beside them: the callers meet it after the other arguments' own errors. A
/// reference to one cell is read as its value, its error at once, as an error given directly is
/// (text/r3/order3.txt: TEXTBEFORE("a-b",C2,1/0) is #N/A with #N/A in C2, while with {#N/A} or C1:C2
/// it is #DIV/0!; TEXTBEFORE("a-b",NA(),1/0) is #N/A).
fn delimiter_texts(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    sv: &mut EvalServices<'_>,
) -> Step<(Vec<ExcelText>, Option<Exit>)> {
    // A union of areas is #VALUE! (Excel 16.0, sweep280 grid: TEXTBEFORE, TEXTAFTER and TEXTSPLIT
    // with the delimiter (A1:A2,B1:B3)).
    if super::kit::is_union(&a[index]) {
        return fail(WorksheetErrorCode::Value);
    }
    // A function value's #VALUE! waits too (Excel 16.0.20625, bands.txt: =TEXTSPLIT("a@b",
    // LAMBDA(x,x),1/0) is #DIV/0!).
    let at_once = a[index].callable_value().is_none() && match a[index].core_ref() {
        CoreRef::Reference(reference) => matches!(reference.areas(), [area] if area.cell_count() == 1),
        CoreRef::Array(_) => false,
        _ => true,
    };
    let held = super::kit::held_cells(site, a, index, sv)?;
    let mut out = Vec::with_capacity(held.cells.len() + 1);
    for (place, (at, value)) in held.cells.iter().enumerate() {
        // A cell that holds an array (a GROUPBY result's) is #VALUE!, which waits as a cell's error
        // does (r14 lam2: TEXTSPLIT("a,b",GROUPBY(k,v,LAMBDA(x,{",",";"}),0,0)) is #VALUE!, with 1/0
        // as the row delimiter #DIV/0!; TEXTBEFORE and TEXTAFTER alike).
        let text = if matches!(value.core_ref(), CoreRef::Array(_) | CoreRef::Reference(_)) {
            Err(Exit::Error(WorksheetErrorCode::Value))
        } else {
            site.text(index, value)
        };
        match text {
            Ok(units) => out.push(ExcelText::from_utf16_code_units(units.into_owned())),
            Err(Exit::Error(code)) if !at_once => {
                // The blank cells before it are empty delimiters too.
                if *at > place as u64 {
                    out.push(ExcelText::from_utf16_code_units(Vec::new()));
                }
                return Ok((out, Some(Exit::Error(code))));
            }
            Err(other) => return Err(other),
        }
    }
    if held.count > held.cells.len() as u64 {
        out.push(ExcelText::from_utf16_code_units(Vec::new()));
    }
    Ok((out, None))
}

fn text_delim(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut EvalServices<'_>,
    side: Side,
) -> Step<CalcValue> {
    // The arguments are read in order, an error or a value that reads as no number the result as
    // it is met; only then are the values checked (Excel 16.0, 2026-12-16, sweep280
    // text/textbefore.txt: TEXTBEFORE("a","-","bad",1/0) is #VALUE!, TEXTBEFORE(#N/A,#DIV/0!)
    // #N/A; Excel 20527, admit2-special-TEXTBEFORE-0069: match_mode 2 then match_end #NULL! is
    // #NULL!).
    let text = text_arg(site, a, 0)?;
    // An error a delimiter's cell or element holds comes after the other arguments' own errors
    // (Excel 16.0.20625, 2026-12-16, text/neon-6ecb4ee1e.txt: TEXTBEFORE("a-b",{"-",#N/A},1/0)
    // is #DIV/0!).
    let (delimiters, held_error) = delimiter_texts(site, a, 1, sv)?;
    // The instance is floored with the tolerance of the date arguments, for one delimiter or
    // several: -0.5 is -1 and 0.9999999999999999 is 1 (Excel 16.0, 2026-12-16, sweep280
    // text/textbefore.txt, with "-", a cell, {"-"}, {"-","b"} and a range).
    let instance = if given(a, 2) {
        let n = site.whole_number_argument(2, &a[2])?;
        tk::date_integer_floor(n) as isize
    } else {
        1
    };
    let mode = flag_number(site, a, 3)?;
    let end = flag_number(site, a, 4)?;
    if let Some(exit) = held_error {
        return Err(exit);
    }
    let case_insensitive = binary(mode, false)?;
    let match_end = binary(end, false)?;
    // An explicitly supplied instance counts possible start positions of the shortest delimiter,
    // rather than just text units: beyond len(text) - len(shortest) + 1 it is #VALUE!, for one
    // delimiter (a one-cell array as a scalar, dc-j9k.159, .160) or several in any order (Excel
    // 16.0.20625, lt2 dc-6hlvj: 1,512 Touchstone probes; dc-j9k.173, .174 for all longer than the
    // text). An empty delimiter among them removes the bound. An omitted instance has its own rules.
    // With an empty text and no empty delimiter, every given instance is past the bound (fn1 Excel
    // 16.0.20527: validated before the fallback and match_end).
    if given(a, 2) && !delimiters.iter().any(|d| d.len_utf16_code_units() == 0) {
        let text_len = text.len_utf16_code_units();
        let Some(shortest) = delimiters.iter().map(ExcelText::len_utf16_code_units).min() else {
            return fail(WorksheetErrorCode::Value);
        };
        if shortest > text_len || instance.unsigned_abs() > text_len - shortest + 1 {
            return fail(WorksheetErrorCode::Value);
        }
    }
    match k::delimited(
        side,
        &text,
        &delimiters,
        instance,
        case_insensitive,
        match_end,
    ) {
        Delimited::Text(found) => Ok(CalcValue::text(found)),
        Delimited::BadInstance => fail(WorksheetErrorCode::Value),
        Delimited::NotFound if a.len() > 5 => {
            if a[5].is_missing() {
                fail(WorksheetErrorCode::NA)
            } else if a[5].callable_value().is_some() {
                // A LAMBDA comes back as it is, which a cell shows as #CALC! (Excel 16.0.20729, engine cases
                // ms-delimgrid-call and -result: `=LET(fn,TEXTBEFORE("none",":",1,0,0,LAMBDA(n,n+2)),fn(3))` is 5).
                Ok(a[5].clone())
            } else {
                // Excel 16.0.20625 (dc-j9k.807, 36 Touchstone probes): the value comes back as text, a
                // blank cell as empty text, with one delimiter or several.
                let units = site.text(5, &a[5])?;
                Ok(CalcValue::text(ExcelText::from_utf16_code_units(units.into_owned())))
            }
        }
        Delimited::NotFound => fail(WorksheetErrorCode::NA),
    }
}

fn textsplit(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    // As in TEXTBEFORE, an error a delimiter's cell or element holds comes after the other
    // arguments' own errors and before match_mode is checked (Excel 16.0.20625, 2026-12-16,
    // text/r3/order.txt: TEXTSPLIT("a,b",{",",#N/A},,1/0) is #DIV/0!, with match_mode 2 #N/A).
    // The delimiters are gone through in the order of their cells, so an empty one before the error makes it
    // #VALUE! (Excel 16.0.20729: `=TEXTSPLIT("a",0,{"";#N/A})`, a range that begins with a blank cell, and
    // `=TEXTSPLIT("a-b",{"",","},{#N/A,";"})`).
    let mut empty_first = false;
    let mut held_error = None;
    let mut read = |index: usize, held_error: &mut Option<Exit>| -> Step<Vec<ExcelText>> {
        let (texts, error) = delimiter_texts(site, a, index, sv)?;
        if held_error.is_none() {
            empty_first |= texts.iter().any(|d| d.len_utf16_code_units() == 0);
            *held_error = error.map(|error| if empty_first { Exit::Error(WorksheetErrorCode::Value) } else { error });
        }
        Ok(texts)
    };
    let columns = if a[1].is_missing() { None } else { Some(read(1, &mut held_error)?) };
    let rows_by = if given(a, 2) { Some(read(2, &mut held_error)?) } else { None };
    let ignore_empty = logical_flag(site, a, 3)?;
    let mode = flag_number(site, a, 4)?;
    if let Some(exit) = held_error {
        // An empty text is #VALUE! before that (Excel 16.0.20729: `=TEXTSPLIT(B1:D1,E1:E15)` with C1 blank and
        // #N/A in E14 is #N/A, #VALUE!, #N/A).
        return if text.len_utf16_code_units() == 0 { fail(WorksheetErrorCode::Value) } else { Err(exit) };
    }
    // match_mode truncates and must then be 0 or 1 (Excel 20527, dc-j9k.546, .547: 2, -1, 3, 255, 1e10
    // and 1e100 are #VALUE!; 0.5, -0.9999 and 1.9 are accepted). ignore_empty takes any number.
    let case_insensitive = binary(mode, false)?;
    // No delimiter at all is #VALUE! once those two are read (Excel 16.0.20625, 2026-12-16,
    // text/neon-6ecb4ee1e.txt: TEXTSPLIT("a,b",,,1/0) is #DIV/0!).
    if columns.is_none() && rows_by.is_none() {
        return fail(WorksheetErrorCode::Value);
    }
    if columns.iter().chain(rows_by.iter()).flatten().any(|d| d.len_utf16_code_units() == 0) {
        return fail(WorksheetErrorCode::Value);
    }
    let pad = pad_with(site, a, sv)?;
    // Empty input has no text to split. Excel's typed Value2 observation
    // w111typed-00282-textsplit-arg1-empty-text is #VALUE!, not a cell of empty text (dc-zsn.7).
    // A text longer than a cell holds is #VALUE! too, however short its pieces: 32,767 units split,
    // 32,768 do not. An error in a delimiter, ignore_empty or match_mode comes first, one in pad_with does
    // not, and a delimiter may be longer; TEXTBEFORE and TEXTAFTER have no such limit (Excel
    // 16.0.20625, 2026-12-22, textsplit-next, 49 questions).
    if !(1..=crate::value::EXCEL_TEXT_MAX_UTF16_CODE_UNITS).contains(&text.len_utf16_code_units()) {
        return fail(WorksheetErrorCode::Value);
    }
    let rows = k::split_grid(&text, columns.as_deref(), rows_by.as_deref(), ignore_empty, case_insensitive);
    if rows.is_empty() {
        return fail(WorksheetErrorCode::Calc);
    }
    let height = rows.len();
    let width = rows.iter().map(Vec::len).max().unwrap_or(1);
    // Padding makes a height-by-width array: one long row and many short ones can ask for far more
    // cells than the text holds (16,384 by 16,385 from 32,767 units). Excel builds it whole
    // (Excel 16.0.20625, cfr2 flag-292 to flag-299: TEXTSPLIT(REPT(",",999)&REPT(";",1099),",",";")
    // is 1100 by 1000, TYPE 64, its last cell #N/A; REPT(",",2047)&REPT(";",2047) is 2048 by 2048).
    // An array past the cells this engine holds in memory ([`super::kit::BUILT_LIMIT`], as for
    // MUNIT) is refused, not an allocation that cannot end.
    if (height as u64).saturating_mul(width as u64) > super::kit::BUILT_LIMIT {
        return Err(site.not_modelled(None));
    }
    // One piece is an array of one cell, as `{"p"}` is, not its text (Excel 16.0.20625, 2026-12-22,
    // text1-one-cell-arrays: `=TYPE(TEXTSPLIT("solo",","))` 64, `=SUM(TEXTSPLIT("77",","))` 0).
    let mut cells = Vec::with_capacity(height * width);
    for row in rows {
        let len = row.len();
        cells.extend(row.into_iter().map(CalcValue::text));
        cells.extend(std::iter::repeat_n(pad.clone(), width - len));
    }
    CalcArray::new(ArrayShape { rows: height, cols: width }, cells)
        .map(CalcValue::array)
        .ok_or_else(|| site.not_modelled(None))
}

/// TEXTSPLIT's pad_with: one value, as a cell would show it. An array, even of one element, and a
/// range of several cells are #VALUE! for the call; a single cell pads with its value, a blank one
/// with a blank; a LAMBDA pads with itself and a union with #VALUE!, each only where padding is needed
/// (Excel 16.0.20625, 2026-12-16, text/textsplit.txt and text/neon-6ecb4ee1e.txt: pad_with {1,2},
/// {"p"}, H:L and OFFSET(A1,{0},0) are #VALUE!; LAMBDA(x,x) shows #CALC!, (A1,B1) pads #VALUE!; 16.0.20729,
/// engine cases ms-delimgrid-blank, -padcall and -padgrid: `=COUNT` of it leaves the padding out, and the LAMBDA
/// taken from the array can be called).
fn pad_with(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    let Some(value) = a.get(5) else {
        return Ok(CalcValue::error(WorksheetErrorCode::NA));
    };
    // A comma with nothing after it pads with the omitted argument (Excel 16.0.20625, 2026-12-24:
    // `=TEXTSPLIT(", ",","," ",0,0,)`), which SUM gives #N/A for (ms-delimgrid-reduce).
    if value.is_missing() || value.callable_value().is_some() {
        return Ok(value.clone());
    }
    if super::kit::is_union(value) {
        return Ok(CalcValue::error(WorksheetErrorCode::Value));
    }
    match value.core_ref() {
        CoreRef::Array(_) => fail(WorksheetErrorCode::Value),
        CoreRef::Reference(reference) => {
            if !matches!(reference.areas(), [area] if area.cell_count() == 1) {
                return fail(WorksheetErrorCode::Value);
            }
            let held = super::kit::held_cells(site, a, 5, sv)?;
            Ok(match held.cells.into_iter().next() {
                Some((_, cell)) if !matches!(cell.core_ref(), CoreRef::Empty) => cell,
                _ => CalcValue::empty(),
            })
        }
        _ => Ok(value.clone()),
    }
}

/// A value's text as VALUETOTEXT and ARRAYTOTEXT write it, concise or strict (text quoted), in the
/// text's own UTF-16 units: half a surrogate pair stays as it is.
fn value_text(site: &Site<'_>, index: usize, value: &CalcValue, strict: bool, out: &mut Vec<u16>) -> Step<()> {
    let quote = u16::from(b'"');
    let quoted = |out: &mut Vec<u16>, units: &[u16]| {
        out.push(quote);
        for &unit in units {
            if unit == quote {
                out.push(quote);
            }
            out.push(unit);
        }
        out.push(quote);
    };
    // A LAMBDA is written λ, a function given by its name that name (Excel 16.0.20625, sweep280
    // misc1: `=VALUETOTEXT(SUM,1)` is "SUM" in quotes, `=ARRAYTOTEXT(HSTACK(LAMBDA(x,x),1))` λ, 1).
    if let Some(callable) = value.callable_value() {
        let name: Vec<u16> = match callable.summary() {
            "LAMBDA" => "λ",
            name => name,
        }
        .encode_utf16()
        .collect();
        if strict {
            quoted(out, &name);
        } else {
            out.extend(name);
        }
        return Ok(());
    }
    match value.core_ref() {
        CoreRef::Number(_) => out.extend_from_slice(&site.text(index, value)?),
        CoreRef::Text(text) if strict => quoted(out, text.utf16_code_units()),
        CoreRef::Text(text) => out.extend_from_slice(text.utf16_code_units()),
        CoreRef::Logical(b) => out.extend(if b { "TRUE" } else { "FALSE" }.encode_utf16()),
        CoreRef::Error(code) => {
            let name: Vec<u16> = k::error_literal(code).encode_utf16().collect();
            // The errors that came with spills, #SPILL!, #CALC! and the others, stand in quotes as a text would (Excel
            // 16.0.20729, engine cases ms-numtxt-classic, -blocked and -filter).
            use WorksheetErrorCode::{Div0, GettingData, NA, Name, Null, Num, Ref, Value};
            // So do the errors of the REGEX functions, kept with their reason.
            let quotes = value.is_error_with_reason()
                || !matches!(code, Null | Div0 | Value | Ref | Name | Num | NA | GettingData);
            if strict && quotes {
                quoted(out, &name);
            } else {
                out.extend(name);
            }
        }
        CoreRef::Empty | CoreRef::Missing => {}
        CoreRef::Array(_) | CoreRef::Reference(_) => return Err(site.not_modelled(Some(index))),
    }
    Ok(())
}

/// A text VALUETOTEXT or ARRAYTOTEXT writes: #CALC! past 32,767 UTF-16 units (Excel 16.0.20625,
/// sweep280 numbers/VALUETOTEXT-long.txt: VALUETOTEXT(REPT("a",32765),1) is 32,767 units long,
/// VALUETOTEXT(REPT("a",32766),1) and ARRAYTOTEXT(SEQUENCE(6000)) are #CALC!).
fn written(shown: Vec<u16>) -> Step<CalcValue> {
    if shown.len() > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
        return fail(WorksheetErrorCode::Calc);
    }
    Ok(CalcValue::text(ExcelText::from_utf16_code_units(shown)))
}

fn valuetotext(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let strict = binary_flag(site, a, 1, true)?;
    let mut shown = Vec::new();
    value_text(site, 0, &a[0], strict, &mut shown)?;
    written(shown)
}

fn arraytotext(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    // An array that is one error value is the result; an error inside an array is shown (Excel
    // 16.0.20430, 2026-10-25, dc-6au: `=ARRAYTOTEXT(#REF!)` #REF!, `=ARRAYTOTEXT(#DIV/0!,1)`
    // #DIV/0!, `=ARRAYTOTEXT({1,#N/A})` "1, #N/A").
    if a[0].callable_value().is_none()
        && let CoreRef::Error(code) = a[0].core_ref()
    {
        return fail(code);
    }
    // Also a blank that a function passes on, `IFERROR(A1,0)` with nothing in A1 (20729, engine case ms-numtxt-blank).
    if a[0].is_missing() || a[0].is_empty() {
        return fail(WorksheetErrorCode::Value);
    }
    // An array of references (OFFSET or INDIRECT lifted over an array, dc-b1l) is #CALC! once the
    // format reads as a number, whatever number (Excel 16.0.20527 through Touchstone sheet cases,
    // 2026-11-17, family reference-arrays: `=ARRAYTOTEXT(OFFSET(A1,{0;1},0),5)` and `,-1)` #CALC!,
    // `,"x")` #VALUE!, `,NA())` #N/A, `=ARRAYTOTEXT(INDIRECT({"A1";"A1,B1"}))` #CALC!, while
    // `=ARRAYTOTEXT({1;2},5)` is #VALUE!).
    if a[0].as_array().is_some_and(|array| {
        array
            .iter_row_major()
            .any(|cell| cell.as_reference().is_some())
    }) {
        if given(a, 1) {
            site.whole_number_argument(1, &a[1])?;
        }
        return fail(WorksheetErrorCode::Calc);
    }
    // The separators alone pass the limit for a range of more than 16,384 cells (32,766 in strict
    // form): #CALC! without reading them.
    if let Some(reference) = a[0].as_reference()
        && let [area] = reference.areas()
        && area.cell_count() > 1
    {
        let cells = usize::try_from(area.cell_count()).unwrap_or(usize::MAX);
        let strict = binary_flag(site, a, 1, true)?;
        let least = if strict { cells.saturating_add(1) } else { cells.saturating_sub(1).saturating_mul(2) };
        if least > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
            return fail(WorksheetErrorCode::Calc);
        }
    }
    let g = grid(site, a, 0, sv)?;
    // A one-cell reference is read as the cell's value: an error there is the result whatever the
    // format, and a blank cell is #VALUE! (Excel 16.0.20527, Touchstone 2026-11-25).
    if a[0].as_reference().is_some() && g.cells.len() == 1 {
        match g.cells[0].core_ref() {
            CoreRef::Error(code) => return fail(code),
            CoreRef::Empty | CoreRef::Missing => return fail(WorksheetErrorCode::Value),
            _ => {}
        }
    }
    let strict = binary_flag(site, a, 1, true)?;
    let array = a[0].as_array().filter(|_| a[0].callable_value().is_none());
    let cols = g.cols.max(1);
    let (list, column) = site.list_marks();
    let mut shown: Vec<u16> = Vec::new();
    if strict {
        shown.push(u16::from(b'{'));
    }
    for (at, value) in g.cells.iter().enumerate() {
        if at > 0 {
            match (strict, at % cols == 0) {
                (true, true) => shown.push(u16::from(b';')),
                (true, false) => shown.extend(column.encode_utf16()),
                (false, _) => shown.extend(list.encode_utf16().chain([u16::from(b' ')])),
            }
        }
        // The grid reads a LAMBDA as #VALUE!, which its text is not.
        let held = match array {
            Some(array) => array.get(at / g.cols, at % g.cols).unwrap_or(value),
            None if a[0].callable_value().is_some() => &a[0],
            None => value,
        };
        value_text(site, 0, held, strict, &mut shown)?;
        if shown.len() > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
            return fail(WorksheetErrorCode::Calc);
        }
    }
    if strict {
        shown.push(u16::from(b'}'));
    }
    written(shown)
}

/// NUMBERVALUE: the text as VALUE reads it once its spaces are taken out, its group separator
/// removed before the first decimal separator, each decimal separator written as the host's and
/// its trailing percent signs taken off, each dividing by 100 (Excel 16.0.20625, sweep280
/// numbers/NUMBERVALUE.txt: 90 calls beside VALUE of the text so made, all equal, from
/// NUMBERVALUE("1 1/2") 46328, the date "11/2", and NUMBERVALUE("(50%)") -0.5 to
/// NUMBERVALUE("%2e309") 2E+307 and NUMBERVALUE("0e400") #VALUE!). The separators default to the
/// locale's.
fn numbervalue(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    // A number is written as the host writes it, with its decimal separator (1.5 is "1,5" under a
    // "," decimal), and read back as any text is.
    let text = match (a[0].core_ref(), site.number_separators()) {
        (CoreRef::Number(_), Some((decimal, _))) if decimal != "." => {
            let point = u16::from(b'.');
            let mut written = Vec::with_capacity(text.len_utf16_code_units());
            for &unit in text.utf16_code_units() {
                if unit == point {
                    written.extend(decimal.encode_utf16());
                } else {
                    written.push(unit);
                }
            }
            ExcelText::from_utf16_code_units(written)
        }
        _ => text,
    };
    if text.len_utf16_code_units() > MAX_READER_TEXT {
        return fail(WorksheetErrorCode::Value);
    }
    let text = ExcelText::from_utf16_code_units(value_text::until_nul(text.utf16_code_units()).to_vec());
    // A separator is its text's first UTF-16 unit. A slot that is present but left empty
    // (NUMBERVALUE(x,,",")) is empty text, #VALUE! as "" is (Excel 16.0.20625.20206, lane fxo4
    // 2026-12-12: =NUMBERVALUE("12.34",,) and =NUMBERVALUE("1,234.5",,",") are #VALUE!). A
    // separator's text is limited as the number's is, when it is read (r14 nv1: 255 units are read,
    // 256 #VALUE!, a decimal's before the group's error: NUMBERVALUE("12.34",REPT(".",256),1/0)).
    // An error as the group comes before an empty decimal (Excel 16.0.20625, 2026-12-24: NUMBERVALUE(0,,#N/A) is #N/A).
    let separator = |index: usize| -> Step<Option<Option<u16>>> {
        if index >= a.len() {
            return Ok(None);
        }
        let first = if a[index].is_missing() {
            None
        } else {
            let separator = text_arg(site, a, index)?;
            if separator.len_utf16_code_units() > MAX_READER_TEXT {
                return fail(WorksheetErrorCode::Value);
            }
            separator.utf16_code_units().first().copied()
        };
        Ok(Some(first))
    };
    let (given_decimal, given_group) = (separator(1)?, separator(2)?);
    if given_decimal == Some(None) || given_group == Some(None) {
        return fail(WorksheetErrorCode::Value);
    }
    let (given_decimal, given_group) = (given_decimal.flatten(), given_group.flatten());
    let (decimal, group) = match (given_decimal, given_group) {
        (Some(decimal), Some(group)) => (Some(decimal), Some(group)),
        (given_decimal, given_group) => {
            let (locale_decimal, locale_group) =
                site.number_separators().ok_or_else(|| site.not_modelled(None))?;
            let locale_decimal = locale_decimal.encode_utf16().next();
            let decimal = given_decimal.or(locale_decimal);
            // The default group is the locale's thousands separator as International reports
            // it, a space where Application's is a no-break space; a decimal that is that
            // separator moves the group to the locale's decimal (Excel 16.0.20625.20206 with "."
            // and U+00A0, lane fxo4 2026-12-12: NUMBERVALUE("12.34", " ") and ("12.34", " x") are
            // 1234, ("1.234.567", " ") 1234567, (".5", " ") 5 and ("12,34", " ") #VALUE!, as with
            // the group "."; ("12.34", U+00A0) and ("12.34", TAB) are 12.34).
            let group = given_group.or_else(|| {
                let group = locale_group
                    .encode_utf16()
                    .next()
                    .map(|c| if c == 0xa0 { 0x20 } else { c });
                if group.is_some() && group == decimal {
                    locale_decimal
                } else {
                    group
                }
            });
            (decimal, group)
        }
    };
    // This is a final argument error; the host VALUE grammar cannot recover it.
    if decimal.is_some() && decimal == group {
        return fail(WorksheetErrorCode::Value);
    }
    // The separators are code units, matched as units: a lone surrogate is a separator as any
    // unit is, and one matching half of a pair leaves the other half, which no reader takes
    // (Excel 16.0.20625: NUMBERVALUE("12"&h&"34",h,",") is 12.34 for h either half of U+1F600
    // alone, and NUMBERVALUE("12"&U+1F600&"34",h,",") #VALUE! for h its high half; dc-3k5n).
    //
    // Only ASCII spaces, tabs, line feeds and carriage returns are ignored in the text. Any other
    // space, control or format character is #VALUE! unless it is a separator, whatever the
    // separators (Excel 16.0.20625.20206, lane fxo4 2026-12-12: "12" & c & "34" for U+00A0, U+1680,
    // U+2002, U+2003, U+2007, U+2009, U+2028, U+202F, U+205F, U+3000, U+0085, VT, FF, U+00AD,
    // U+180E, U+200B, U+200C and U+FEFF is #VALUE!, and 12.34 with c as the decimal separator).
    // A group character is removed only before the explicit decimal.
    // After it a Unicode space or control survives as invalid text, even
    // without a locale profile (Excel 20625, dc-3k5n).
    //
    // The text VALUE reads: spaces taken out, the group separator removed before the first
    // decimal separator, each decimal separator written as the host's, and the trailing percent
    // signs taken off, each dividing by 100.
    // The host's decimal: its profile's, else the one its settings name, which the reader then
    // reads with them (`read_value`).
    let host_decimal = match site.environment().and_then(|environment| environment.profile.as_ref()) {
        Some(profile) => Some(profile.decimal_separator),
        None => site.number_separators().and_then(|(decimal, _)| crate::locale::working_separator(decimal)),
    };
    let units = text.utf16_code_units();
    let mut after_decimal = false;
    let mut read: Vec<u16> = Vec::with_capacity(units.len());
    let mut at = 0;
    while at < units.len() {
        let (ch, width) = match char::decode_utf16(units[at..].iter().copied()).next() {
            Some(Ok(ch)) => (Some(ch), ch.len_utf16()),
            _ => (None, 1),
        };
        let unit = units[at];
        if ch.is_some_and(k::numbervalue_ignores) {
        } else if Some(unit) == decimal {
            after_decimal = true;
            read.extend(host_decimal.unwrap_or(".").encode_utf16());
            at += 1;
            continue;
        } else if Some(unit) == group && !after_decimal {
            at += 1;
            continue;
        } else if ch.is_some_and(|ch| ch.is_whitespace() || ch.is_control() || is_format_character(ch)) {
            return fail(WorksheetErrorCode::Value);
        } else {
            read.extend_from_slice(&units[at..at + width]);
        }
        at += width;
    }
    let kept = read.iter().rposition(|&unit| unit != u16::from(b'%')).map_or(0, |last| last + 1);
    let (base, percents) = (&read[..kept], (read.len() - kept) as u32);
    // Percent signs and group separators alone are 0, as empty text is (Excel 16.0.20625.20206,
    // lane fxo4 2026-12-12: ("%,", ".", ",") and ("%.", ",", ".") are 0).
    if base.is_empty() {
        return site.number(0.0);
    }
    let value = CalcValue::text(ExcelText::from_utf16_code_units(base.to_vec()));
    let number = if host_decimal.is_some() {
        read_value(site, &[value], 0)?.value()
    } else {
        // When the host's separators are unknown (both were given) only what reads no setting is
        // read: a plain decimal number. A lone surrogate is in no number form, as the reader holds it.
        if char::decode_utf16(base.iter().copied()).any(|unit| unit.is_err()) {
            return fail(WorksheetErrorCode::Value);
        }
        match coerce::number(&value) {
            Ok(Numeric::Decimal(decimal)) => site.argument(0, decimal.nearest())?,
            Ok(Numeric::Number(number)) => number,
            Err(Stop::Error(code)) => return fail(code),
            Err(Stop::NotModelled) => return Err(site.not_modelled(Some(0))),
        }
    };
    site.number(k::numbervalue_percent(number, percents))
}

/// A Unicode format character (general category Cf) of the BMP.
fn is_format_character(ch: char) -> bool {
    matches!(
        ch,
        '\u{00ad}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061c}'
            | '\u{06dd}'
            | '\u{070f}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
    )
}

/// The case sensitivity of the REGEX functions: 0 (the default) case-sensitive, 1 not.
fn case_sensitive(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<bool> {
    Ok(!binary_flag(site, a, index, false)?)
}

fn regex(
    site: &Site<'_>,
    text: &ExcelText,
    pattern: &ExcelText,
    case_sensitive: bool,
    first_only: bool,
) -> Step<k::RegexMatches> {
    regex_up_to(site, text, pattern, case_sensitive, first_only.then_some(1))
}

/// The first `limit` matches, every match for `None`.
fn regex_up_to(
    site: &Site<'_>,
    text: &ExcelText,
    pattern: &ExcelText,
    case_sensitive: bool,
    limit: Option<usize>,
) -> Step<k::RegexMatches> {
    let compiled = compiled_regex(site, text, pattern, case_sensitive)?;
    compiled.matches(&text.to_string_lossy(), limit).map_err(|error| regex_exit(site, error))
}

/// `pattern`, ready to search `text`.
fn compiled_regex(
    site: &Site<'_>,
    text: &ExcelText,
    pattern: &ExcelText,
    case_sensitive: bool,
) -> Step<k::RegexPattern> {
    // Half of a surrogate pair is no text to PCRE2 (Excel 16.0.20625: REGEXTEST of one is #VALUE!).
    if !tk::is_well_formed(text) || !tk::is_well_formed(pattern) {
        return fail(WorksheetErrorCode::Value);
    }
    k::parse_regex_pattern(&pattern.to_string_lossy(), case_sensitive).map_err(|error| regex_exit(site, error))
}

fn regex_exit(site: &Site<'_>, error: k::PatternError) -> Exit {
    match error {
        k::PatternError::Invalid | k::PatternError::TooLong => Exit::Error(WorksheetErrorCode::Value),
        k::PatternError::Unsupported => site.not_modelled(Some(1)),
    }
}

/// A REGEX function's `result`: an error of its own is kept with its reason
/// ([`CalcValue::error_with_reason`]), one of its arguments stays what it was.
fn with_reason(a: &[CalcValue], result: Step<CalcValue>) -> Step<CalcValue> {
    match result {
        Err(Exit::Error(code)) if !a.iter().any(|value| value.as_error() == Some(code)) => {
            Ok(CalcValue::error_with_reason(code))
        }
        other => other,
    }
}

fn regextest(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    let pattern = text_arg(site, a, 1)?;
    let sensitive = case_sensitive(site, a, 2)?;
    let k::RegexMatches { found, .. } = regex(site, &text, &pattern, sensitive, true)?;
    Ok(CalcValue::logical(!found.is_empty()))
}

/// A match's text, as long as it is: a REGEX function given a text longer than a cell holds
/// returns all of it (Excel: LEN(REGEXEXTRACT(REGEXREPLACE(REPT("a",20000),"a","bb"),"b+")) is
/// 40000).
fn regex_text(chars: &[char], (start, end): (usize, usize)) -> CalcValue {
    let units: Vec<u16> = chars[start..end].iter().collect::<String>().encode_utf16().collect();
    CalcValue::text(ExcelText::from_utf16_code_units(units))
}

/// REGEXEXTRACT's row of matches or groups, an array for one of them too (text1-one-cell-arrays:
/// `=TYPE(REGEXEXTRACT("a77b","[0-9]+",1))` is 64, `=SUM(..)` of it 0).
fn regex_row(cells: Vec<CalcValue>) -> CalcValue {
    CalcValue::array(
        CalcArray::new(
            ArrayShape {
                rows: 1,
                cols: cells.len(),
            },
            cells,
        )
        .expect("a nonempty row of matches"),
    )
}

/// REGEXEXTRACT: the first match (return_mode 0), a row of every match (1) or a row of the first
/// match's groups (2). A fraction of return_mode is cut off. Its value is checked once
/// case_sensitivity is read and before the pattern is: `=REGEXEXTRACT("ab","a",3,1/0)` and
/// `=REGEXEXTRACT("ab","[",3,1/0)` are #DIV/0! (Excel 16.0.20625, 2026-12-23).
fn regexextract(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    let pattern = text_arg(site, a, 1)?;
    let mode = if given(a, 2) {
        site.whole_number_argument(2, &a[2])?.trunc()
    } else {
        0.0
    };
    let sensitive = case_sensitive(site, a, 3)?;
    let (every_match, groups) = (mode == 1.0, mode == 2.0);
    if !(mode == 0.0 || every_match || groups) {
        return fail(WorksheetErrorCode::Value);
    }
    let compiled = compiled_regex(site, &text, &pattern, sensitive)?;
    // Groups of a pattern without any are #VALUE!, with a match or not (fn5 regex001/006).
    if groups && compiled.group_count() == 0 {
        return fail(WorksheetErrorCode::Value);
    }
    let k::RegexMatches { chars, found, .. } = compiled
        .matches(&text.to_string_lossy(), (!every_match).then_some(1))
        .map_err(|error| regex_exit(site, error))?;
    let Some(first) = found.first() else {
        return fail(WorksheetErrorCode::NA);
    };
    // Fn5 regex003..005 settle the horizontal shape. Lifted fn2 roots078/079
    // retain each call's first cell through the existing evaluator.
    Ok(if every_match {
        regex_row(found.iter().map(|m| regex_text(&chars, m.whole)).collect())
    } else if groups {
        let group = |range: &Option<_>| match range {
            Some(range) => regex_text(&chars, *range),
            None => CalcValue::error_with_reason(WorksheetErrorCode::NA),
        };
        regex_row(first.groups.iter().map(group).collect())
    } else {
        regex_text(&chars, first.whole)
    })
}

/// REGEXREPLACE: the selected matches replaced, the replacement read as PCRE2's extended
/// substitution reads it ([`k::parse_replacement`]). A positive occurrence n replaces the n-th match
/// and scans no further, a negative one counts from the end, 0 (and anything between -1 and 1)
/// replaces every match (Excel 16.0.20625: occurrence 2.9 is 2, -1.9 is -1, 0.5 replaces all).
/// The replacement is read only when a substitution is made: syntax PCRE2 rejects, or a group the
/// pattern lacks, is #VALUE! then and harmless without a match.
fn regexreplace(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    let pattern = text_arg(site, a, 1)?;
    let replacement = text_arg(site, a, 2)?;
    let occurrence = if given(a, 3) {
        site.whole_number_argument(3, &a[3])?.trunc()
    } else {
        0.0
    };
    let sensitive = case_sensitive(site, a, 4)?;
    // A positive occurrence scans no further than that match.
    let limit = (occurrence > 0.0).then_some(occurrence as usize);
    let matches = regex_up_to(site, &text, &pattern, sensitive, limit)?;
    let found = &matches.found;
    let selected = if occurrence == 0.0 {
        found.as_slice()
    } else {
        let index = if occurrence > 0.0 {
            Some(occurrence as usize - 1)
        } else {
            found.len().checked_sub((-occurrence).min(usize::MAX as f64) as usize)
        };
        index
            .and_then(|i| found.get(i))
            .map(std::slice::from_ref)
            .unwrap_or_default()
    };
    if selected.is_empty() {
        return Ok(CalcValue::text(text));
    }
    // Half of a surrogate pair is no text to write in a match's place either: #VALUE! once a match
    // is replaced (Excel 16.0.20625, cfr2 12-text-functions: REGEXREPLACE("ab","a",h) is #VALUE!
    // for h either half of U+1F600 alone, REGEXREPLACE("ab","z",h) "ab").
    if !tk::is_well_formed(&replacement) {
        return fail(WorksheetErrorCode::Value);
    }
    let replacement = k::parse_replacement(&replacement.to_string_lossy());
    match k::substitute(&matches, selected, &replacement) {
        Ok(out) => {
            let units: Vec<u16> = out.iter().collect::<String>().encode_utf16().collect();
            Ok(CalcValue::text(ExcelText::from_utf16_code_units(units)))
        }
        Err(k::PatternError::Invalid) => fail(WorksheetErrorCode::Value),
        Err(k::PatternError::TooLong) => fail(WorksheetErrorCode::Calc),
        Err(k::PatternError::Unsupported) => Err(site.not_modelled(Some(2))),
    }
}

/// ASC and DBCS change character widths only under a double-byte language; under every other
/// profile, and under ja-JP with a system code page of another language (16.0.20729, dc-nq3s7),
/// Excel gives the text as it is (Excel 16.0.20527 under en-ZA, the catalogue's sheet
/// dczsn3_bytes: full-width and half-width forms, kana, CJK and Hangul are kept). Under the
/// ja-JP, ko-KR and zh-CN profiles they are refused (bead dc-zsn.3).
///
/// Both read at most 255 UTF-16 code units, a longer text #VALUE!, from a cell too (Excel
/// 16.0.20625, 2026-12-19, sweep280 text/r10 chars1.txt: of 255 a's, of U+0000 and 254 a's and of
/// 127 emoji and "a" the text, of 256 a's typed or in a cell, of 128 emoji and of 255 a's and
/// U+0000 #VALUE!); a lone surrogate is kept. The limit is measured under en-ZA only, so a
/// double-byte language refuses a long text as it refuses a short one.
fn width_conversion(site: &Site<'_>, a: &[CalcValue], widens: bool) -> Step<CalcValue> {
    // An argument's error comes first, whatever the language; a blank cell and a left-out argument
    // read as empty text.
    let text = text_arg(site, a, 0)?;
    // No language can change the width of a string with no characters (Excel captures of ASC("") and
    // DBCS("")), and ASC, which only narrows, leaves ASCII as it is under every profile.
    let units = text.utf16_code_units();
    let known = site.environment().is_some_and(|e| e.profile.is_some());
    let settled = units.is_empty() || known && !widens && units.len() <= 255 && units.iter().all(|&unit| unit < 0x80);
    if !settled && double_byte_language(site) {
        return Err(site.not_modelled(None));
    }
    if text.len_utf16_code_units() > 255 {
        return fail(WorksheetErrorCode::Value);
    }
    Ok(CalcValue::text(text))
}

/// Whether the call's language is one of the double-byte languages under which ASC, DBCS and
/// PHONETIC are not measured (ja-JP, ko-KR, zh-CN). A call without a locale profile is refused.
fn double_byte_language(site: &Site<'_>) -> bool {
    !matches!(site.environment().and_then(|e| e.profile.as_ref()),
        Some(profile) if !matches!(profile.id, LocaleId::JaJp | LocaleId::KoKr | LocaleId::ZhCn | LocaleId::ZhTw))
}

/// PHONETIC under a language with no phonetic guide is #N/A, for a text cell and a blank one
/// alike, and for a cell holding an error, a range and a union of areas (Excel under en-ZA:
/// PHONETIC of a blank cell, and of a cell holding x in the catalogue oracle's capture; Excel
/// 16.0.20625, cfr2 N09: of a cell holding #DIV/0!, of (A1,A2) and of A1:A4 #N/A). Under a
/// double-byte language it is not modelled.
fn phonetic(site: &Site<'_>, a: &[CalcValue], sv: &mut EvalServices<'_>) -> Step<CalcValue> {
    if double_byte_language(site) {
        return Err(site.not_modelled(None));
    }
    let _ = (a, sv);
    fail(WorksheetErrorCode::NA)
}

/// HYPERLINK: the friendly name as it is, or the link location when the call has no second
/// argument. A friendly name written but left empty is blank, as a blank cell is, and shows 0
/// (Excel 16.0.20625, sweep280 lookup r9 Q1: `=HYPERLINK("x",)` and `=HYPERLINK("x",G20)` over a
/// blank G20 are 0, TYPE 1). A link location longer than 255 UTF-16 units is #VALUE!, before the
/// friendly name is read (sweep280 lookup r12 A13: `=HYPERLINK(REPT("a",256),1/0)` is #VALUE!).
fn hyperlink(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let location = text_arg(site, a, 0)?;
    if location.utf16_code_units().len() > 255 {
        return fail(WorksheetErrorCode::Value);
    }
    match a.get(1) {
        Some(value) => match value.core_ref() {
            CoreRef::Empty | CoreRef::Missing => Ok(CalcValue::number(0.0)),
            CoreRef::Array(_) | CoreRef::Reference(_) => Err(site.not_modelled(Some(1))),
            // A LAMBDA is given back as it is, a function value that shows #CALC! (Excel 16.0.20625,
            // sweep280 money r5 HYPL: ISERROR(HYPERLINK("http://x",LAMBDA(x,x))) is FALSE).
            _ => Ok(value.clone()),
        },
        _ => Ok(CalcValue::text(location)),
    }
}

/// BAHTTEXT's words: the digits 0 to 9, the places from tens to hundred thousands, and the
/// others, in Thai.
const THAI_DIGITS: [&str; 10] = [
    "\u{0e28}\u{0e39}\u{0e19}\u{0e22}\u{0e4c}",
    "\u{0e2b}\u{0e19}\u{0e36}\u{0e48}\u{0e07}",
    "\u{0e2a}\u{0e2d}\u{0e07}",
    "\u{0e2a}\u{0e32}\u{0e21}",
    "\u{0e2a}\u{0e35}\u{0e48}",
    "\u{0e2b}\u{0e49}\u{0e32}",
    "\u{0e2b}\u{0e01}",
    "\u{0e40}\u{0e08}\u{0e47}\u{0e14}",
    "\u{0e41}\u{0e1b}\u{0e14}",
    "\u{0e40}\u{0e01}\u{0e49}\u{0e32}",
];
const THAI_PLACES: [&str; 6] = [
    "",
    "\u{0e2a}\u{0e34}\u{0e1a}",
    "\u{0e23}\u{0e49}\u{0e2d}\u{0e22}",
    "\u{0e1e}\u{0e31}\u{0e19}",
    "\u{0e2b}\u{0e21}\u{0e37}\u{0e48}\u{0e19}",
    "\u{0e41}\u{0e2a}\u{0e19}",
];
const THAI_MILLION: &str = "\u{0e25}\u{0e49}\u{0e32}\u{0e19}";
const THAI_ET: &str = "\u{0e40}\u{0e2d}\u{0e47}\u{0e14}";
const THAI_YI: &str = "\u{0e22}\u{0e35}\u{0e48}";
const THAI_BAHT: &str = "\u{0e1a}\u{0e32}\u{0e17}";
const THAI_EXACT: &str = "\u{0e16}\u{0e49}\u{0e27}\u{0e19}";
const THAI_SATANG: &str = "\u{0e2a}\u{0e15}\u{0e32}\u{0e07}\u{0e04}\u{0e4c}";
const THAI_MINUS: &str = "\u{0e25}\u{0e1a}";

/// A whole number (decimal digits, no leading zero) in Thai words: groups of six digits joined by
/// the word for a million; a one in the units after any other digit is "et", a two in the tens is
/// "yi", and a one in the tens is the tens word alone.
fn thai_number(digits: &str) -> String {
    let bytes = digits.as_bytes();
    let mut out = String::new();
    let length = bytes.len();
    for (at, &byte) in bytes.iter().enumerate() {
        let digit = usize::from(byte - b'0');
        let from_right = length - 1 - at;
        let place = from_right % 6;
        if digit != 0 {
            match place {
                0 if digit == 1 && at > 0 => out.push_str(THAI_ET),
                1 if digit == 1 => {}
                1 if digit == 2 => out.push_str(THAI_YI),
                _ => out.push_str(THAI_DIGITS[digit]),
            }
            out.push_str(THAI_PLACES[place]);
        }
        if place == 0 && from_right > 0 {
            out.push_str(THAI_MILLION);
        }
    }
    out
}

/// BAHTTEXT: the number rounded to satang (two places, from its 15-digit reading, a half away
/// from zero) in Thai words. Retained BAHTTEXT readings keep the original negative sign
/// even when rounding leaves zero baht and zero satang; signed zero itself has no minus word.
/// A number past Excel's largest is written from the 15 digits its text shows, which have no
/// sign (Excel 16.0.20625, 2026-12-19, sweep280 text/r10 fixed1.txt: of ROUND(8E+307*2,-308)
/// and of its negation two hundred followed by 51 millions, of ROUND(±1.75E+307*10,-307) one
/// hundred and eighty followed by them, as their texts 2E+308 and 1.8E+308 are).
fn bahttext(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let n = num_as_stored(site, a, 0)?;
    let (whole, fraction) = if a[0].is_excel_overflow() {
        format::decimal_digits(crate::number_text::overflow_decimal(n), 2)
    } else {
        format::digits(n, 2)
    };
    // False for the stored NaN of a number past Excel's largest.
    let negative = n < 0.0;
    let satang = fraction.trim_start_matches('0');
    let mut out = String::new();
    if negative {
        out.push_str(THAI_MINUS);
    }
    if !whole.is_empty() {
        out.push_str(&thai_number(&whole));
        out.push_str(THAI_BAHT);
    }
    if satang.is_empty() {
        if whole.is_empty() {
            out.push_str(THAI_DIGITS[0]);
            out.push_str(THAI_BAHT);
        }
        out.push_str(THAI_EXACT);
    } else {
        out.push_str(&thai_number(satang));
        out.push_str(THAI_SATANG);
    }
    Ok(crate::catalogue::kit::text_value(&out))
}

/// ENCODEURL: the text's UTF-8 bytes with every byte but the ASCII letters, digits, `-`, `.` and
/// `_` written as `%` and two upper-case hex digits; a number or logical is first read as text, as
/// `&` reads it. Excel 16.0.20430 (dc-uar, the catalogue oracle's sheet dcuar_text): `~` is
/// encoded, `ENCODEURL("a b")` is `a%20b`, `ENCODEURL(1E+20)` is `1E%2B20`, and
/// `LEN(ENCODEURL(REPT("é",10000)))` is #VALUE!.
/// It reads what a cell holds: a computed text longer than 32,767 units is #VALUE!, even when a
/// U+0000 comes early; and its result is shorter than a cell's text, at most 32,766 units, as if
/// the 32,767-unit buffer also held the result's terminating NUL (Excel 16.0.20625, sweep280 cfr2
/// S26: of "a", U+0000 and 40,000 b's from REGEXREPLACE #VALUE!, `LEN(ENCODEURL(REPT("a",32764)&" "))`,
/// a 32,767-unit result, #VALUE!).
/// The text ends at its first U+0000, and a lone surrogate before it is #VALUE! (Excel 16.0.20625,
/// 2026-12-19, sweep280 text/r10 chars1.txt: of "ab", U+0000 "ab", of "a", U+0000, U+D83D "a"; of
/// "a", U+DE00, "b" and of U+D83D, U+0000, "a" #VALUE!; of U+0000 and "b" empty text).
fn encodeurl(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let text = text_arg(site, a, 0)?;
    if text.len_utf16_code_units() > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
        return fail(WorksheetErrorCode::Value);
    }
    let Ok(text) = String::from_utf16(value_text::until_nul(text.utf16_code_units())) else {
        return fail(WorksheetErrorCode::Value);
    };
    let mut out: Vec<u16> = Vec::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_') {
            out.push(u16::from(byte));
        } else {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            out.push(u16::from(b'%'));
            out.push(u16::from(HEX[usize::from(byte >> 4)]));
            out.push(u16::from(HEX[usize::from(byte & 15)]));
        }
        if out.len() >= EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
            return fail(WorksheetErrorCode::Value);
        }
    }
    Ok(CalcValue::text(ExcelText::from_utf16_code_units(out)))
}

/// FILTERXML (dc-uar), ported from OxFunc (web_text_xml_family.rs at 6fca3518, which used
/// sxd-document and sxd-xpath) and fitted to Excel 16.0.20527, measured through the catalogue
/// oracle's dcuar_text rows on 2026-10-29, and to Excel 16.0.20625 (sweep280 cfr2 N11 and whole r7
/// arr1):
///
/// - Invalid XML or XPath, a result that is not a node set, and an empty node set give #VALUE!.
/// - An element's value is its own text children, joined (`<b>x<c>y</c>z</b>` is `xz`), each piece
///   of ordinary text (character references included) without the XML white space (space, tab, CR,
///   LF) at its two ends, a CDATA section and text under `xml:space="preserve"` as they are:
///   `<a> x <![CDATA[y]]> z </a>` is `xyz`, `<a>&#32;<![CDATA[ ]]></a>` one space, `&#10;TRUE&#10;`
///   the logical, `1  &#10; 2` keeps its inner white space; an attribute's value is trimmed so too
///   (`x=' b '` is `b`, `x='   '` no value). Ordinary text of white space only is
///   discarded before XPath evaluation; text holding a character reference stays visible to XPath
///   (`//*[text()]` finds `<a>&#32;</a>`), its value empty. Nodes without a value and nodes other
///   than elements or attributes give #VALUE! in their own spill cell (dc-j9k.172).
/// - Names match by namespace as the start tags declare them, read from the parsed document's tags
///   (text that only looks like a declaration, `data-xmlns='1'` or `xmlns='x'` as element text, is
///   no declaration; `xmlns=''` is one, of no namespace). The declarations of all tags form one
///   table, `xmlns` under the empty name and `xmlns:p` under `p`: a name given two namespaces makes
///   every path #VALUE! (`<r><a xmlns='u'/><b xmlns='w'/><c>3</c></r>` and `//c` too), the same
///   declaration twice is one. The prefix `xml` is always declared; a prefix the document does not
///   declare is #VALUE!.
/// - The root element's own `xmlns` qualifies the path, as text, under the prefix `xldefault`
///   (which a path may also write): unless the path holds an apostrophe, each piece of it between slashes that is not empty, does not start with `@`, `*`
///   or `.` and holds no `:` or `(` is given that namespace (`//b`, `r/b`, `//b[1]`, `(//b)[1]`,
///   `//b[@x]` find `<b>` under `<r xmlns='u'>`; `//child::b`, `//b[last()]`, `//*[b]`,
///   `//b | //*[local-name()='b']` look for `<b>` of no namespace; `/r/ b` and ` //b` qualify a
///   piece of spaces, which is no name: #VALUE!). The split is of the text, inside predicates and
///   string literals too (sweep280 whole r9 fx8, fx9, 117 fresh questions): `//b[c]` and
///   `//b[c/d]/e` look for `<c>` of no namespace, `//b[./c]` and `//c[../e]` qualify it,
///   `//b[e]/e | //f` finds only `<f>`, `//b[@x="1/2"]` compares with `1/d:2`, and
///   `//b[@x="a:b"]/e`, `//c[parent::p:b]` and `//b[starts-with(@x,"1")]` leave their piece whole,
///   so `<b>` and `<c>` are of no namespace there. A root `xmlns=''` qualifies with no namespace,
///   which names no element: `//b` is #VALUE!, `//*[self::b]` finds it. Without an `xmlns` on the
///   root nothing is qualified (`<r><b xmlns='u'>x</b></r>`: `//b` is #VALUE!).
/// - Each value reads as a cell entry would: a number (digits beyond the 15th significant one
///   dropped, `3.14159265358979323` is 3.14159265358979), a date, a time, a percentage, a
///   currency amount or a fraction under the call's locale profile ([`crate::value_text`]),
///   `TRUE` or `FALSE` in any case as a logical when the text is just that word (spaces kept by
///   `xml:space="preserve"` or a CDATA section leave it text); any other text stays text (`#N/A` too).
/// - Several nodes give a column.
fn filterxml(site: &Site<'_>, a: &[CalcValue]) -> Step<CalcValue> {
    let value = |exit| Exit::Error(exit);
    // Half a surrogate pair is no XML character: #VALUE! (Excel 16.0.20625, sweep280 lookup r13
    // A28: the document `<r><a>`, the high half of U+1F600 by MIDB, `</a></r>`).
    let text = |index: usize| -> Step<String> {
        let units = site.text(index, &a[index])?;
        String::from_utf16(&units).map_err(|_| value(WorksheetErrorCode::Value))
    };
    let xml = text(0)?;
    let path = text(1)?;
    // sxd parses CDATA and the pieces of character data around references as Text.
    // Mark their origins until the pieces have been joined into XPath text nodes.
    if filterxml_path_is_deep(&path) {
        return Err(site.not_modelled(Some(1)));
    }
    let marker = filterxml_marker(&xml);
    let cdata_marker = format!("{marker}C");
    let reference_marker = format!("{marker}R");
    let (xml, tags) = filterxml_mark_text_sources(&xml, &cdata_marker, &reference_marker);
    let package =
        sxd_document::parser::parse(&xml).map_err(|_| value(WorksheetErrorCode::Value))?;
    let document = package.as_document();
    if filterxml_is_deep(document) {
        return Err(site.not_modelled(Some(0)));
    }
    let declared = filterxml_namespaces(&tags)?;
    let written_tags = filterxml_name_elements(document, &tags);
    let elements = filterxml_elements(document);
    // The root's own xmlns is a declaration of the prefix xldefault, beside the document's own: a
    // document that declares xldefault with another namespace gives the name two, #VALUE!, and the
    // same one is the same declaration. Of the root's declarations of that name the later stands,
    // and the path is qualified when it is the xmlns (Excel 16.0.20625, sweep280 lookup r13 K-fx,
    // L-fx, M-fx, Q-fx, R-fx: under `<r xmlns='u'>` the literal "1/2" in a path reads back as
    // `1/xldefault:2` and `//xldefault:b` finds b; `xmlns:xldefault='w'` on any element makes
    // `//b`, `//*` and `//*[name()='b']` #VALUE!, `'u'` inside the root leaves `//b` finding;
    // `<r xmlns='u' xmlns:xldefault='u'>` leaves "1/2" as it is and `//b` #VALUE!, while
    // `<r xmlns:xldefault='u' xmlns='u'>` qualifies; `<r xmlns:xldefault='w'>` alone is a prefix as
    // any other).
    let root = tags.first();
    let root_default = root.and_then(|tag| tag.default.as_deref());
    if let Some(uri) = root_default
        && declared.iter().any(|(prefix, known)| prefix == FILTERXML_ROOT_PREFIX && known != uri)
    {
        return fail(WorksheetErrorCode::Value);
    }
    let written = filterxml_prefixes(&path);
    for (_, prefix) in &written {
        let own = root_default.is_some() && prefix == FILTERXML_ROOT_PREFIX;
        if prefix != "xml" && !own && !declared.iter().any(|(declared, _)| declared == prefix) {
            return fail(WorksheetErrorCode::Value);
        }
    }
    let qualified = root.is_some_and(|tag| !tag.root_prefix_after);
    let path = match root_default.filter(|_| qualified) {
        Some(_) => filterxml_qualified(path, FILTERXML_ROOT_PREFIX),
        None => path,
    };
    let cdata = filterxml_normalize_text(&elements, &cdata_marker, &reference_marker);
    let rewritten = super::xpath::rewritten(&path);
    if filterxml_path_is_deep(&rewritten) {
        return Err(site.not_modelled(Some(1)));
    }
    let expression = sxd_xpath::Factory::new()
        .build(&rewritten)
        .ok()
        .flatten()
        .ok_or(value(WorksheetErrorCode::Value))?;
    // Excel's declaration text reads a tab, line feed or carriage return in a namespace as a space,
    // while the document's names keep it: such a prefix names no element (Excel 16.0.20625, sweep280
    // lookup r13 N-fx, O-fx: under `<r xmlns='u&#9;q'>` or a tab written there, `//a` and
    // `//xldefault:a` are #VALUE! and `//*[local-name()='a']` finds a; `xmlns:p='u&#9;q'` likewise
    // for `//p:a`; `xmlns='u q'` and `'u&#32;q'` find).
    let declared_as = |uri: &str| uri.replace(['\t', '\n', '\r'], " ");
    let mut context = sxd_xpath::Context::new();
    super::xpath::register(&mut context);
    context.set_namespace("xml", FILTERXML_XML_NAMESPACE);
    for (prefix, uri) in declared.iter().filter(|(prefix, _)| !prefix.is_empty()) {
        context.set_namespace(prefix, &declared_as(uri));
    }
    // An empty namespace names no element: no element's name holds it.
    if let Some(uri) = root_default {
        context.set_namespace(FILTERXML_ROOT_PREFIX, &declared_as(uri));
    }
    let result = expression
        .evaluate(&context, document.root())
        .map_err(|_| value(WorksheetErrorCode::Value))?;
    let sxd_xpath::Value::Nodeset(nodes) = result else {
        return fail(WorksheetErrorCode::Value);
    };
    let mut nodes = nodes.document_order();
    filterxml_attributes_as_written(&mut nodes, &written_tags);
    if nodes.is_empty() {
        return fail(WorksheetErrorCode::Value);
    }
    let mut cells = Vec::with_capacity(nodes.len());
    for node in nodes {
        use sxd_xpath::nodeset::Node;
        let text = match node {
            Node::Element(element) => {
                let preserved = filterxml_preserved(element);
                Some(
                    element
                        .children()
                        .into_iter()
                        .filter_map(|child| child.text())
                        .map(|text| {
                            if preserved || cdata.contains(&text) {
                                text.text()
                            } else {
                                text.text().trim_matches(FILTERXML_WHITE_SPACE)
                            }
                        })
                        .collect::<String>(),
                )
            }
            Node::Attribute(attribute) => Some(attribute.value().trim_matches(FILTERXML_WHITE_SPACE).to_owned()),
            _ => None,
        };
        let cell = match text.as_deref().filter(|text| !text.is_empty()) {
            Some(text) => match filterxml_value(site, text) {
                Ok(cell) => cell,
                Err(Exit::Error(code)) => CalcValue::error(code),
                Err(fault) => return Err(fault),
            },
            None => CalcValue::error(WorksheetErrorCode::Value),
        };
        cells.push(vec![cell]);
    }
    // One node gives its value, not an array of one cell, unlike TEXTSPLIT and REGEXEXTRACT (Excel
    // 16.0.20625, one-element-results: `=TYPE(FILTERXML("<a><b>1</b></a>","//b"))` is 1, with two
    // nodes 64).
    if cells.len() == 1 {
        return Ok(cells.remove(0).remove(0));
    }
    CalcArray::from_rows(cells)
        .map(CalcValue::array)
        .ok_or_else(|| site.not_modelled(None))
}

/// The prefix the root element's own `xmlns` has in a path (see [`filterxml`]).
const FILTERXML_ROOT_PREFIX: &str = "xldefault";

/// The namespace the prefix `xml` names in every document.
pub(super) const FILTERXML_XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";

/// Puts the attributes of one element in the order written, which the library does not keep (Excel 16.0.20729,
/// docs/reviews/smart-fuzzer/xml-attributes.md: `=FILTERXML("<x a='1' b='2'/>","//@*")` is 1, 2).
fn filterxml_attributes_as_written<'d>(
    nodes: &mut [sxd_xpath::nodeset::Node<'d>],
    tags: &[(sxd_document::dom::Element<'d>, &FilterxmlTag)],
) {
    fn owner<'d>(node: &sxd_xpath::nodeset::Node<'d>) -> Option<sxd_document::dom::Element<'d>> {
        node.attribute().and_then(|attribute| attribute.parent())
    }
    // The elements come in document order in both.
    let mut tags = tags.iter();
    for run in nodes.chunk_by_mut(|a, b| owner(a).is_some() && owner(a) == owner(b)).filter(|run| run.len() > 1) {
        let Some(element) = owner(&run[0]) else { continue };
        let Some((_, tag)) = tags.find(|(held, _)| *held == element) else { return };
        run.sort_by_key(|node| {
            node.attribute().and_then(|attribute| {
                let name = attribute.name();
                tag.attributes.iter().position(|written| {
                    let (prefixed, local) = written.split_once(':').map_or((false, written.as_str()), |(_, local)| (true, local));
                    local == name.local_part() && prefixed == name.namespace_uri().is_some()
                })
            })
        });
    }
}

/// XML's white space.
pub(super) const FILTERXML_WHITE_SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

fn filterxml_xml_whitespace(text: &str) -> bool {
    text.chars().all(|c| FILTERXML_WHITE_SPACE.contains(&c))
}

/// How deep elements may stand inside each other: a limit of this engine. The XPath library reads an
/// element's text by recursion.
const FILTERXML_DEPTH_LIMIT: usize = 256;

fn filterxml_is_deep(document: sxd_document::dom::Document<'_>) -> bool {
    let mut level: Vec<_> = document.root().children().into_iter().filter_map(|child| child.element()).collect();
    for _ in 0..FILTERXML_DEPTH_LIMIT {
        level = level.into_iter().flat_map(|element| element.children()).filter_map(|child| child.element()).collect();
        if level.is_empty() {
            return false;
        }
    }
    true
}

/// Whether a path nests brackets, or chains operators, further than this engine takes it: the XPath
/// library reads and evaluates both by recursion.
fn filterxml_path_is_deep(path: &str) -> bool {
    const BRACKETS: usize = 64;
    const OPERATORS: usize = 512;
    let (mut quote, mut depth, mut operators) = (None, 0usize, 0);
    for c in path.chars() {
        match (quote, c) {
            (Some(expected), c) => {
                if expected == c {
                    quote = None;
                }
            }
            (None, '\'' | '"') => quote = Some(c),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth = depth.saturating_sub(1),
            (None, '|' | '+' | '-' | '*' | '=' | '<' | '>') => operators += 1,
            _ => {}
        }
        if depth > BRACKETS {
            return true;
        }
    }
    operators += ["and", "or", "div", "mod"].map(|word| path.matches(word).count()).iter().sum::<usize>();
    operators > OPERATORS
}

/// A short text `xml` does not hold: U+E000, a number and U+E001.
fn filterxml_marker(xml: &str) -> String {
    let held: std::collections::HashSet<usize> = xml
        .split('\u{e000}')
        .skip(1)
        .filter_map(|piece| piece[..piece.find('\u{e001}')?].parse().ok())
        .collect();
    let free = (0..).find(|number| !held.contains(number)).expect("fewer numbers held than there are");
    format!("\u{e000}{free}\u{e001}")
}

/// The document's elements, in no particular order.
fn filterxml_elements<'d>(document: sxd_document::dom::Document<'d>) -> Vec<sxd_document::dom::Element<'d>> {
    let mut elements = Vec::new();
    let mut pending: Vec<_> = document.root().children().into_iter().filter_map(|child| child.element()).collect();
    while let Some(element) = pending.pop() {
        pending.extend(element.children().into_iter().filter_map(|child| child.element()));
        elements.push(element);
    }
    elements
}

/// A start tag as written: whether its name has a prefix, its `xmlns` (empty for `xmlns=''`) and
/// its `xmlns:p` declarations.
struct FilterxmlTag {
    prefixed: bool,
    /// The names of its attributes, in the order written.
    attributes: Vec<String>,
    default: Option<String>,
    prefixes: Vec<(String, String)>,
    /// Whether an `xmlns:xldefault` stands after the tag's `xmlns` (see [`filterxml`]).
    root_prefix_after: bool,
}

/// The start tag `tag` (`<p:r a='1' xmlns='u'>`, `<b/>`), or `None` for another piece of markup,
/// and the tag as the parser is to read it: each namespace name trimmed of XML white space at its
/// ends, as Excel reads it (`xmlns:p='u '` and `xmlns:q='u'` name one namespace, `xmlns=' '` none).
fn filterxml_tag(tag: &str) -> Option<(FilterxmlTag, String)> {
    let body = tag.strip_prefix('<').filter(|body| !body.starts_with(['/', '!', '?']))?;
    let name_end = body.find(FILTERXML_WHITE_SPACE).unwrap_or(body.len());
    let name = body[..name_end].trim_end_matches(['/', '>']);
    let mut out = FilterxmlTag { prefixed: name.contains(':'), attributes: Vec::new(), default: None, prefixes: Vec::new(), root_prefix_after: false };
    let mut written = String::with_capacity(tag.len());
    written.push('<');
    written.push_str(&body[..name_end]);
    let mut rest = &body[name_end..];
    while let Some(equals) = rest.find('=') {
        let attribute = rest[..equals].trim_matches(FILTERXML_WHITE_SPACE);
        let quoted = rest[equals + 1..].trim_start_matches(FILTERXML_WHITE_SPACE);
        let quote = quoted.chars().next().filter(|quote| matches!(quote, '\'' | '"'))?;
        let close = quoted[1..].find(quote)? + 1;
        let (before, after) = rest.split_at(rest.len() - quoted.len());
        let declared = attribute == "xmlns" || attribute.starts_with("xmlns:");
        let read = filterxml_attribute_value(&quoted[1..close]);
        let value = read.as_deref().unwrap_or_default().trim_matches(FILTERXML_WHITE_SPACE);
        written.push_str(before);
        if declared && read.is_some() {
            written.push('\'');
            for c in value.chars() {
                match c {
                    '&' => written.push_str("&amp;"),
                    '<' => written.push_str("&lt;"),
                    '\'' => written.push_str("&apos;"),
                    '\t' | '\n' | '\r' => written.push_str(&format!("&#{};", u32::from(c))),
                    c => written.push(c),
                }
            }
            written.push('\'');
        } else {
            written.push_str(&after[..=close]);
        }
        rest = &quoted[close + 1..];
        if attribute == "xmlns" {
            out.default = Some(value.to_owned());
            out.root_prefix_after = false;
        } else if let Some(prefix) = attribute.strip_prefix("xmlns:") {
            out.root_prefix_after |= prefix == FILTERXML_ROOT_PREFIX && out.default.is_some();
            out.prefixes.push((prefix.to_owned(), value.to_owned()));
        } else {
            out.attributes.push(attribute.to_owned());
        }
    }
    written.push_str(rest);
    Some((out, written))
}

/// A namespace declaration's value with its references replaced, white space kept as written (the
/// document's names hold it so: sweep280 lookup r13 O-fx), or `None` when a reference in it is
/// ill-formed (an entity XML does not define, `&` without `;`, a character reference to no
/// character), which leaves the document ill-formed.
fn filterxml_attribute_value(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let end = at + rest[at..].find(';')?;
        let name = &rest[at + 1..end];
        let named = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name
                .strip_prefix("#x")
                .map(|hex| u32::from_str_radix(hex, 16))
                .or_else(|| name.strip_prefix('#').map(str::parse::<u32>))
                .and_then(Result::ok)
                .and_then(char::from_u32),
        };
        out.push(named?);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// The namespaces the start tags declare, each prefix with its namespace and `xmlns` under the
/// empty name; a name declared with two namespaces is #VALUE! (see [`filterxml`]). Excel declares
/// them to the path in a text of its own, each namespace between apostrophes, so a namespace that
/// holds an apostrophe, `&` or `<` leaves that text ill-formed and every path #VALUE! (Excel
/// 16.0.20625, sweep280 lookup r13 J-fx, M-fx: `<r xmlns='u&lt;'>`, `xmlns='u&#39;'`,
/// `xmlns:p='u&amp;'` and `<c xmlns='u&lt;'>` inside the root make `//a` and `//*` #VALUE!, while
/// `xmlns='u&gt;'`, `'u&quot;'` and `'u&#65;'` find).
fn filterxml_namespaces(tags: &[FilterxmlTag]) -> Step<Vec<(String, String)>> {
    let mut declared: Vec<(String, String)> = Vec::new();
    let written = tags.iter().flat_map(|tag| {
        let default = tag.default.iter().map(|uri| ("", uri.as_str()));
        default.chain(tag.prefixes.iter().map(|(prefix, uri)| (prefix.as_str(), uri.as_str())))
    });
    for (prefix, uri) in written {
        if uri.contains(['\'', '&', '<']) {
            return fail(WorksheetErrorCode::Value);
        }
        match declared.iter().find(|(known, _)| known == prefix) {
            Some((_, known)) if known != uri => return fail(WorksheetErrorCode::Value),
            Some(_) => {}
            None => declared.push((prefix.to_owned(), uri.to_owned())),
        }
    }
    Ok(declared)
}

/// Gives each element without a prefix the namespace of the nearest `xmlns` on it or around it, as
/// its start tag (`tags`, in document order) declares it: the parser keeps no `xmlns=''` and no
/// `xmlns` written on a prefixed element.
fn filterxml_name_elements<'d, 't>(
    document: sxd_document::dom::Document<'d>,
    tags: &'t [FilterxmlTag],
) -> Vec<(sxd_document::dom::Element<'d>, &'t FilterxmlTag)> {
    fn elements<'d>(children: Vec<sxd_document::dom::ChildOfElement<'d>>) -> Vec<sxd_document::dom::Element<'d>> {
        let mut children: Vec<_> = children.into_iter().filter_map(|child| child.element()).collect();
        children.reverse();
        children
    }
    let mut tags = tags.iter();
    let mut named = Vec::new();
    let roots = document.root().children().into_iter().filter_map(|child| child.element());
    let mut pending: Vec<_> = roots.map(|root| (root, None::<String>)).collect();
    while let Some((element, around)) = pending.pop() {
        let Some(tag) = tags.next() else { break };
        named.push((element, tag));
        let default = match &tag.default {
            Some(uri) => Some(uri.clone()).filter(|uri| !uri.is_empty()),
            None => around,
        };
        if !tag.prefixed {
            let local = element.name().local_part();
            element.set_name(sxd_document::QName::with_namespace_uri(default.as_deref(), local));
        }
        pending.extend(elements(element.children()).into_iter().map(|child| (child, default.clone())));
    }
    named
}

/// `path` with each bare piece between slashes given `prefix` (see [`filterxml`]). A path that
/// holds an apostrophe is left as written, its names of no namespace: under
/// `<m xmlns='u:1'><k v='5'>7</k></m>`, `//k[@v="5"]` is 7 and `//k[@v='5']` #VALUE! (Excel
/// 16.0.20625, cfr2 B19-aggregate), while `//*[local-name()='b']` under `<r xmlns='u'>` still
/// finds `<b>`: the path is read, not refused (whole r8 filterxml-ns2).
fn filterxml_qualified(path: String, prefix: &str) -> String {
    if path.contains('\'') {
        return path;
    }
    let piece = |piece: &str| {
        if piece.is_empty() || piece.starts_with(['@', '*', '.']) || piece.contains([':', '(']) {
            piece.to_owned()
        } else {
            format!("{prefix}:{piece}")
        }
    };
    path.split('/').map(piece).collect::<Vec<_>>().join("/")
}

/// Whether the element's text is kept as it is: `xml:space="preserve"` on it or its nearest
/// ancestor that says either.
fn filterxml_preserved(element: sxd_document::dom::Element<'_>) -> bool {
    let space = (FILTERXML_XML_NAMESPACE, "space");
    let mut at = Some(element);
    while let Some(element) = at {
        match element.attribute_value(space) {
            Some("preserve") => return true,
            Some("default") => return false,
            _ => at = element.parent().and_then(|parent| parent.element()),
        }
    }
    false
}

/// The text with CDATA sections and text holding references marked, and its start tags in order.
fn filterxml_mark_text_sources(
    xml: &str,
    cdata_marker: &str,
    reference_marker: &str,
) -> (String, Vec<FilterxmlTag>) {
    let mut tags = Vec::new();
    let mut output = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = rest.find('<') {
        let (text, markup) = rest.split_at(start);
        if text.contains('&') {
            output.push_str(reference_marker);
        }
        output.push_str(text);
        let special = [("<![CDATA[", "]]>"), ("<!--", "-->"), ("<?", "?>")]
            .into_iter()
            .find_map(|(open, close)| markup.strip_prefix(open).map(|body| (open, body, close)));
        let end = if let Some((open, body, close)) = special {
            body.find(close).map(|end| open.len() + end + close.len())
        } else {
            let mut quote = None;
            markup.bytes().enumerate().find_map(|(at, byte)| {
                match (quote, byte) {
                    (Some(expected), byte) if expected == byte => quote = None,
                    (None, b'\'' | b'"') => quote = Some(byte),
                    (None, b'>') => return Some(at + 1),
                    _ => {}
                }
                None
            })
        };
        let Some(end) = end else {
            output.push_str(markup);
            return (output, tags);
        };
        let (tag, tail) = markup.split_at(end);
        if let Some(body) = tag.strip_prefix("<![CDATA[") {
            output.push_str("<![CDATA[");
            output.push_str(cdata_marker);
            output.push_str(body);
        } else if let Some((start, written)) = filterxml_tag(tag).filter(|_| special.is_none()) {
            tags.push(start);
            output.push_str(&written);
        } else {
            output.push_str(tag);
        }
        rest = tail;
    }
    output.push_str(rest);
    (output, tags)
}

/// Joins the pieces of each run of ordinary text into one text node, drops a run of white space only
/// that holds no character reference (unless preserved), and returns the CDATA sections' text nodes.
fn filterxml_normalize_text<'d>(
    elements: &[sxd_document::dom::Element<'d>],
    cdata_marker: &str,
    reference_marker: &str,
) -> Vec<sxd_document::dom::Text<'d>> {
    use sxd_document::dom::ChildOfElement;
    let mut cdata = Vec::new();
    for &element in elements {
        let preserve = filterxml_preserved(element);
        let mut children = element.children().into_iter().peekable();
        while let Some(child) = children.next() {
            let ChildOfElement::Text(text) = child else { continue };
            if let Some(section) = text.text().strip_prefix(cdata_marker) {
                text.set_text(section);
                cdata.push(text);
                continue;
            }
            let mut referenced = false;
            let mut combined = String::new();
            let mut piece = |text: &str| match text.strip_prefix(reference_marker) {
                Some(rest) => {
                    referenced = true;
                    combined.push_str(rest);
                }
                None => combined.push_str(text),
            };
            piece(text.text());
            while let Some(ChildOfElement::Text(next)) = children.peek()
                && !next.text().starts_with(cdata_marker)
            {
                piece(next.text());
                next.remove_from_parent();
                children.next();
            }
            if preserve || referenced || !filterxml_xml_whitespace(&combined) {
                text.set_text(&combined);
            } else {
                text.remove_from_parent();
            }
        }
    }
    cdata
}

/// The namespace prefixes an XPath expression's names use (`p` of `//p:b`), outside its string
/// literals, each with the byte where it starts; an axis (`child::`) is not one.
fn filterxml_prefixes(path: &str) -> Vec<(usize, String)> {
    let chars: Vec<(usize, char)> = path.char_indices().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i].1;
        if c == '\'' || c == '"' {
            i += 1;
            while i < chars.len() && chars[i].1 != c {
                i += 1;
            }
            i += 1;
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len()
                && (chars[i].1.is_alphanumeric() || matches!(chars[i].1, '_' | '-' | '.'))
            {
                i += 1;
            }
            let colon = |at: usize| chars.get(at).map(|(_, c)| *c) == Some(':');
            if colon(i) && !colon(i + 1) {
                out.push((chars[start].0, chars[start..i].iter().map(|(_, c)| c).collect()));
            }
            if colon(i) && colon(i + 1) {
                i += 2;
            }
            continue;
        }
        i += 1;
    }
    out
}

/// `2024-01-02T12:00:00Z` as `2024-01-02 12:00:00`; `None` for a text that is no such date and time.
fn filterxml_timestamp(text: &str) -> Option<String> {
    let (date, time) = text.split_once('T')?;
    let time = time.strip_suffix('Z').unwrap_or(time);
    let digits = |part: &str, len: usize| part.len() == len && part.bytes().all(|byte| byte.is_ascii_digit());
    let mut parts = date.split('-');
    let dated = parts.next().is_some_and(|part| digits(part, 4))
        && parts.next().is_some_and(|part| digits(part, 2))
        && parts.next().is_some_and(|part| digits(part, 2))
        && parts.next().is_none();
    let (whole, fraction) = time.split_once('.').map_or((time, None), |(whole, fraction)| (whole, Some(fraction)));
    let timed = matches!(whole.split(':').count(), 2 | 3)
        && whole.split(':').all(|part| digits(part, 2))
        && fraction.is_none_or(|fraction| digits(fraction, fraction.len().max(1)));
    (dated && timed).then(|| format!("{date} {time}"))
}

/// A node's value as FILTERXML gives it, read as a cell entry would read it (see [`filterxml`]).
fn filterxml_value(site: &Site<'_>, text: &str) -> Step<CalcValue> {
    // No value is longer than a text's 32,767 units (the node's text is part of the document,
    // which is no longer, and XML's references only shorten what they stand for).
    if text.encode_utf16().count() > EXCEL_TEXT_MAX_UTF16_CODE_UNITS {
        return fail(WorksheetErrorCode::Value);
    }
    let shown = crate::catalogue::kit::text_value(text);
    // A node's text longer than a cell entry's 255 units stays text, counted as the node gives it,
    // before the reader drops its spaces (Excel 16.0.20625, sweep280 lookup r13 J-fx: 254 zeros and
    // 5 are 5, 255 zeros and 5 text; 253 zeros and .5 are 0.5; cfr2 B16: 255 preserved spaces and
    // 5 are text, while S28's 256 spaces and 5 not preserved are 5, the node's text being `5`).
    if text.encode_utf16().count() > 255 {
        return Ok(shown);
    }
    // A logical is the node's text when that text is the word itself: spaces around it, which a
    // number's reading drops, keep it text (Excel 16.0.20625, cfr2 fx-fn-moj-4: 251 or 252
    // preserved spaces before TRUE, TRUE before 252 and a CDATA of 252 spaces and TRUE are text).
    if text.eq_ignore_ascii_case("TRUE") || text.eq_ignore_ascii_case("FALSE") {
        return Ok(CalcValue::logical(text.eq_ignore_ascii_case("TRUE")));
    }
    let trimmed = text.trim_matches(' ');
    let plain = crate::catalogue::kit::text_value(trimmed);
    if let Ok(Numeric::Decimal(decimal)) = site.plain_number(&plain) {
        return match decimal.nearest() {
            Ok(n) => site.number(n),
            Err(_) => Ok(shown),
        };
    }
    // Text VALUE does not read stays text; it needs a profile only where reading it does. An XML date and time is
    // read as Excel reads one with a space for the `T` (docs/reviews/smart-fuzzer/xml-timestamp.md).
    let stamp = filterxml_timestamp(trimmed);
    let units: Vec<u16> = stamp.as_deref().unwrap_or(text).encode_utf16().collect();
    match read_text(site, &units, None, false)? {
        Some(reading) => site.number(reading.value()),
        None => Ok(shown),
    }
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 value_fn |s, a, sv| { value(s, a, sv.lotus_evaluation()) }
    2 text_fn |s, a, sv| { text(s, a) }
    3 fixed_fn |s, a, sv| { fixed(s, a) }
    4 dollar_fn |s, a, sv| { dollar(s, a) }
    5 numbervalue_fn |s, a, sv| { numbervalue(s, a) }
    6 valuetotext_fn |s, a, sv| { valuetotext(s, a) }
    7 arraytotext_fn |s, a, sv| { arraytotext(s, a, sv) }
    8 bahttext_fn |s, a, sv| { bahttext(s, a) }
    9 asc_fn |s, a, sv| { width_conversion(s, a, false) }
    10 dbcs_fn |s, a, sv| { width_conversion(s, a, true) }
    // JIS: Excel 16.0.20527 for Windows answers #NAME? to every call (the fn1-jis bank rows,
    // text, number, logical and empty arguments alike), so the name is held as absent. JIS is not
    // in the dispatch table (Excel holds no such name), no spelling resolves to it (a formula
    // meets it as an unknown name, Catalogue::resolve_surface), and its member number sits apart
    // from the table's so that no neighbouring ID resolves to an entry the table does not admit.
    100 jis_fn |s, a, sv| { fail(WorksheetErrorCode::Name) }
    // PHONETIC's reference takes only an operand that may give one (dc-mx3x, Excel 16.0.20527,
    // 2026-11-07, Formula2 and Formula alike): `=PHONETIC(2)`, `=PHONETIC({1,2})` and
    // `=PHONETIC(1+1)` are refused, `=PHONETIC(B1)` and `=PHONETIC(INDEX(B1:B3,0))` enter.
    12 phonetic_fn |s, a, sv| { phonetic(s, a, sv) }
    13 textbefore_fn |s, a, sv| { text_delim(s, a, sv, Side::Before) }
    14 textafter_fn |s, a, sv| { text_delim(s, a, sv, Side::After) }
    15 textsplit_fn |s, a, sv| { textsplit(s, a, sv) }
    16 regextest_fn |s, a, sv| { with_reason(a, regextest(s, a)) }
    17 regexextract_fn |s, a, sv| { with_reason(a, regexextract(s, a)) }
    18 regexreplace_fn |s, a, sv| { with_reason(a, regexreplace(s, a)) }
    19 encodeurl_fn |s, a, sv| { encodeurl(s, a) }
    20 filterxml_fn |s, a, sv| { filterxml(s, a) }
    21 hyperlink_fn |s, a, sv| { hyperlink(s, a) }
    // USDOLLAR: the legacy name of DOLLAR (BIFF 204); Excel 20625 answers it as DOLLAR, in the
    // locale's currency (R1.00 under en-ZA; gt2 bank row USDOLLAR, dc-7fjrd).
    22 usdollar_fn |s, a, sv| { dollar(s, a) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::call::{FunctionCallScratch, PreparedArguments, invoke};
    use crate::catalogue::{Notation, catalogue};
    use crate::locale::{DateSystem, format_profile};
    use crate::value::NumericMode;

    struct Args(Vec<CalcValue>);

    impl PreparedArguments for Args {
        fn count(&self) -> usize {
            self.0.len()
        }

        fn argument(&mut self, index: usize) -> CalcValue {
            self.0[index].clone()
        }
    }

    fn run_filterxml(xml: &str, path: &str, environment: Option<&CalcEnvironment>) -> CalcValue {
        let target = catalogue()
            .resolve_surface(Notation::Call, "FILTERXML")
            .expect("FILTERXML entry");
        let mut args = Args(vec![
            crate::catalogue::kit::text_value(xml),
            crate::catalogue::kit::text_value(path),
        ]);
        let mut services = EvalServices::new(&NumericMode::Fast);
        if let Some(env) = environment {
            services = services.with_environment(env);
        }
        let mut scratch = FunctionCallScratch::default();
        invoke(target, &mut args, &mut services, &mut scratch).expect("FILTERXML call succeeds")
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn filterxml_follows_locale_separators_for_plain_decimals() {
        let env = |profile: FormatProfile| CalcEnvironment {
            date_system: DateSystem::System1900,
            compatibility_version: 1,
            excel_version: crate::ExcelVersion::NEWEST,
            profile: Some(profile),
            now: None,
        };
        let en_us = env(format_profile(LocaleId::EnUs));
        let de_de = env(format_profile(LocaleId::DeDe));
        let fr_fr = env(format_profile(LocaleId::FrFr));
        let en_za = env(format_profile(LocaleId::EnZa));
        let us_comma_dot = env(format_profile(LocaleId::EnUs).with_separators(",", ".").unwrap());
        let us_comma_space = env(format_profile(LocaleId::EnUs).with_separators(",", " ").unwrap());

        assert_eq!(
            run_filterxml("<x><v>1.234</v></x>", "//v", Some(&en_us)),
            CalcValue::number(1.234)
        );
        assert_eq!(
            run_filterxml("<x><v>1.234</v></x>", "//v", Some(&de_de)),
            CalcValue::number(1234.0)
        );
        assert_eq!(
            run_filterxml("<x><v>12.345</v></x>", "//v", Some(&de_de)),
            CalcValue::number(12345.0)
        );
        assert_eq!(
            run_filterxml("<x><v>1.234</v></x>", "//v", Some(&fr_fr)),
            crate::catalogue::kit::text_value("1.234")
        );
        assert_eq!(
            run_filterxml("<x><v>1.234</v></x>", "//v", Some(&en_za)),
            crate::catalogue::kit::text_value("1.234")
        );
        assert_eq!(
            run_filterxml("<x><v>1.234</v></x>", "//v", Some(&us_comma_dot)),
            CalcValue::number(1234.0)
        );
        assert_eq!(
            run_filterxml("<x><v>1.234</v></x>", "//v", Some(&us_comma_space)),
            crate::catalogue::kit::text_value("1.234")
        );
        assert_eq!(
            run_filterxml("<x><v>1.234</v></x>", "//v", None),
            CalcValue::number(1.234)
        );
        assert_eq!(
            run_filterxml("<x><v>1E+400</v></x>", "//v", Some(&en_us)),
            crate::catalogue::kit::text_value("1E+400")
        );
        assert_eq!(
            run_filterxml("<x><v>1.000000000000009</v></x>", "//v", Some(&en_us)),
            CalcValue::number(1.0)
        );
        assert_eq!(
            run_filterxml("<x><v>12345678901234567%</v></x>", "//v", Some(&en_us)),
            CalcValue::number(1.23456789012345e14)
        );
    }

    /// The 255-unit cap counts the node's text as given (Excel 16.0.20625, cfr2 B16 and S28).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn filterxml_counts_a_node_text_before_its_spaces_are_dropped() {
        let preserved = format!("<r><a xml:space='preserve'>{}5</a></r>", " ".repeat(255));
        assert_eq!(
            run_filterxml(&preserved, "//a", None),
            crate::catalogue::kit::text_value(&format!("{}5", " ".repeat(255)))
        );
        let ordinary = format!("<r><a>{}5</a></r>", " ".repeat(256));
        assert_eq!(run_filterxml(&ordinary, "//a", None), CalcValue::number(5.0));
        let short = format!("<r><a xml:space='preserve'>{}5</a></r>", " ".repeat(254));
        assert_eq!(run_filterxml(&short, "//a", None), CalcValue::number(5.0));
    }

    /// The root's xmlns qualifies the bare steps of a path without an apostrophe (Excel
    /// 16.0.20625, cfr2 B19-aggregate: `//k[@v="5"]` is 7, `//k[@v='5']`, `//k[position()=2]` and
    /// `//p/text()` #VALUE!).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn filterxml_qualifies_a_path_without_an_apostrophe() {
        let xml = "<m xmlns='u:1'><k v='5'>7</k><k v='6'>8</k></m>";
        let value = CalcValue::error(WorksheetErrorCode::Value);
        assert_eq!(run_filterxml(xml, "//k[@v=\"5\"]", None), CalcValue::number(7.0));
        assert_eq!(run_filterxml(xml, "//k[@v='5']", None), value);
        let found = run_filterxml("<r xmlns='u'><b>5</b></r>", "//*[local-name()='b']", None);
        assert_eq!(found, CalcValue::number(5.0));
        let two = "<m xmlns='u:1'><k>11</k><k>22</k></m>";
        assert_eq!(run_filterxml(two, "//k[position()=2]", None), value);
        let text = "<m><k xml:space='preserve'>   TRUE   </k><p>9</p></m>";
        assert_eq!(run_filterxml(text, "//p/text()", None), value);
    }

    /// A logical is the word alone; spaces kept around it leave text (Excel 16.0.20625, cfr2
    /// fx-fn-moj-4: 251 preserved spaces and TRUE, 255 units, are text; `<a>TRUE</a>` is TRUE).
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn filterxml_reads_a_logical_only_from_the_word_alone() {
        let padded = format!("{}TRUE", " ".repeat(251));
        let preserved = format!("<r><a xml:space='preserve'>{padded}</a></r>");
        assert_eq!(run_filterxml(&preserved, "//a", None), crate::catalogue::kit::text_value(&padded));
        assert_eq!(run_filterxml("<r><a>TRUE</a></r>", "//a", None), CalcValue::logical(true));
        assert_eq!(run_filterxml("<r><a>&#10;false&#10;</a></r>", "//a", None), CalcValue::logical(false));
    }

    /// Excel 16.0.20625 (flag-294): `=COUNTA(TEXTSPLIT(REPT(",",999)&REPT(";",1099),",",";"))`
    /// is 1,100,000, past the 1,048,576-cell wasm32 cap.
    /// Native-only: the array is past a 32-bit program's cap.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn textsplit_builds_arrays_within_grid_limit() {
        let text = format!("{}{}", ",".repeat(999), ";".repeat(1099));
        let split_target = catalogue()
            .resolve_surface(Notation::Call, "TEXTSPLIT")
            .expect("TEXTSPLIT entry");
        let mut split_args = Args(vec![
            crate::catalogue::kit::text_value(&text),
            crate::catalogue::kit::text_value(","),
            crate::catalogue::kit::text_value(";"),
        ]);
        let mut services = EvalServices::new(&NumericMode::Fast);
        let mut scratch = FunctionCallScratch::default();
        let split = invoke(split_target, &mut split_args, &mut services, &mut scratch)
            .expect("TEXTSPLIT builds 1100x1000 array");
        assert_eq!(
            split.as_array().map(CalcArray::shape),
            Some(ArrayShape {
                rows: 1100,
                cols: 1000,
            })
        );
        let counta_target = catalogue()
            .resolve_surface(Notation::Call, "COUNTA")
            .expect("COUNTA entry");
        let mut counta_args = Args(vec![split]);
        let count = invoke(counta_target, &mut counta_args, &mut services, &mut scratch)
            .expect("COUNTA succeeds");
        assert_eq!(count, CalcValue::number(1_100_000.0));
    }
}
