//! The engineering family fragment ported from OxFunc (functions/ at 6fca3518): the radix
//! conversions (BIN2DEC to OCT2HEX), the bit functions, the complex-number functions (COMPLEX and
//! the IM functions), the Bessel functions, DELTA, GESTEP and CONVERT. The kernels are OxFunc's
//! ([`crate::ported`]), except the Bessel functions' ([`crate::ported::bessel`], written clean-room
//! under dc-96l.3).
//!
//! The radix functions refuse a logical argument with #VALUE! (a required argument left out is
//! #N/A before it reaches them, call.rs given_as), and check an explicit places argument before
//! the number. A complex-number argument is a number, or text in the complex form (any other text is
//! #NUM!); a logical is #VALUE! and a blank is 0.

use super::kit::{fail, given, num, num_as_stored, reject_logical, numeral_text, out, out_text, out_with_subnormal, read, read_each, text_value};
use crate::kernel::{Exit, Site, Step};
use crate::ported::complex_family::{
    ParsedComplex, format_complex_text, normalize_zero, parse_complex_text_with, suffix_from_operands,
};
use crate::ported::engineering_radix_family as radix;
use crate::ported::real_policy::beyond_every_number;
use crate::ported::{self as k};
use crate::value::{CalcValue, CoreRef, ExcelText, WorksheetErrorCode};

use calc_catalogue::ported::engineering::{CODE, ENTRIES as DECLARATIONS};

/// The optional places argument, a whole number from 1 to 10, read and checked before the number
/// (Neon N01, cfr2 ask: with B1 holding =1/0, `=BIN2HEX(B1,0)` and `=DEC2BIN(B1,0)` are #NUM!, and
/// `=DEC2BIN(5,Z1)` with Z1 blank is #NUM!, a blank places being 0).
fn places(site: &Site<'_>, a: &[CalcValue]) -> Step<Option<usize>> {
    if a.len() > 1 && !a[1].is_missing() {
        reject_logical(&a[1])?;
        let p = num(site, a, 1)?;
        radix::normalize_places(Some(p)).map_err(Exit::Error)
    } else {
        Ok(None)
    }
}

fn from_decimal(
    site: &Site<'_>,
    a: &[CalcValue],
    kernel: fn(f64, Option<usize>) -> Result<ExcelText, WorksheetErrorCode>,
) -> Step<CalcValue> {
    let p = places(site, a)?;
    reject_logical(&a[0])?;
    let n = num(site, a, 0)?;
    out_text(kernel(n, p))
}

fn to_decimal(
    site: &Site<'_>,
    a: &[CalcValue],
    kernel: fn(&str) -> Result<f64, WorksheetErrorCode>,
) -> Step<CalcValue> {
    reject_logical(&a[0])?;
    let t = numeral_text(site, a, 0)?;
    out(site, kernel(&t))
}

fn between(
    site: &Site<'_>,
    a: &[CalcValue],
    kernel: fn(&str, Option<usize>) -> Result<ExcelText, WorksheetErrorCode>,
) -> Step<CalcValue> {
    let p = places(site, a)?;
    reject_logical(&a[0])?;
    let t = numeral_text(site, a, 0)?;
    out_text(kernel(&t, p))
}

fn marks_exchanged(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '.' => ',',
            ',' => '.',
            c => c,
        })
        .collect()
}

/// A value as a complex number.
fn complex_of(site: &Site<'_>, index: usize, value: &CalcValue) -> Step<ParsedComplex> {
    match value.core_ref() {
        // A LAMBDA, an array's element too, is no complex number (Excel 16.0.20625, sweep280:
        // IMSUM("2+3i",LAMBDA(x,x)) and IMPRODUCT(HSTACK(1,SUM)) are #VALUE!).
        _ if value.callable_value().is_some() => fail(WorksheetErrorCode::Value),
        CoreRef::Number(n) => Ok(ParsedComplex::new(n, 0.0, None)),
        // Half a surrogate pair is a character in no complex number (see kit::numeral_text).
        CoreRef::Text(t) => {
            let text = String::from_utf16_lossy(t.utf16_code_units());
            // With a comma as the decimal separator "1,5+2i" is the number and "1.5+2i" #NUM! (Excel 16.0.20625,
            // docs/research/locale-regions-2026-12-23): the decimal grammar gets the marks exchanged.
            let comma = site.number_separators().is_some_and(|(decimal, _)| decimal == ",");
            let text = if comma { marks_exchanged(&text) } else { text };
            // Coefficients outside the decimal grammar use numeric argument coercion (dc-3k5n).
            let mut refusal = None;
            let parsed = parse_complex_text_with(&text, &mut |coefficient| {
                let written = if comma { marks_exchanged(coefficient) } else { coefficient.to_owned() };
                match site.coerced_text(index, &text_value(&written)) {
                    // Without a locale profile text that could be a date, time or percentage is not
                    // read at all: a refusal, never #NUM! (fuzz dc-j9k.726: IMLOG10("44/2") is 16103's log).
                    // The reader is asked only for a coefficient the decimal grammar did not read: one of
                    // its shape is past the range, #NUM!, and any other with a digit may be such text, a
                    // dashed date too (sweep280, Excel 16.0.20625, whole r12 s10: IMREAL("1+2024-01-02i")
                    // is 1 and IMREAL("2024-01-02i") 2024, their imaginary coefficients read as dates).
                    Ok(None)
                        if coefficient.bytes().any(|b| b.is_ascii_digit())
                            && !crate::ported::complex_family::decimal_shaped(coefficient) =>
                    {
                        refusal.get_or_insert(site.not_modelled(Some(index)));
                        None
                    }
                    Ok(read) => read,
                    Err(Exit::Error(_)) => None,
                    Err(other) => {
                        refusal.get_or_insert(other);
                        None
                    }
                }
            });
            if let Some(refusal) = refusal {
                return Err(refusal);
            }
            parsed.ok_or(Exit::Error(WorksheetErrorCode::Num))
        }
        CoreRef::Logical(_) => fail(WorksheetErrorCode::Value),
        CoreRef::Error(code) => fail(code),
        CoreRef::Empty | CoreRef::Missing => Ok(ParsedComplex::new(0.0, 0.0, None)),
        // An array an array holds as an element is no complex number (Excel 16.0.20625:
        // IMSUM(GROUPBY({1;2},{3;4},LAMBDA(x,x),0,0)) is #VALUE!, with {"3i";"4i"} too).
        CoreRef::Array(_) => fail(WorksheetErrorCode::Value),
        CoreRef::Reference(_) => Err(site.not_modelled(Some(index))),
    }
}

/// A complex-number result as its text, with the suffix the operands use.
fn complex_text(
    site: &Site<'_>,
    value: Result<ParsedComplex, WorksheetErrorCode>,
    operands: &[ParsedComplex],
) -> Step<CalcValue> {
    let suffix = suffix_from_operands(operands).map_err(Exit::Error)?;
    let value = value.map_err(Exit::Error)?;
    // A part below the normal range is shown as the formatter shows it, "0" or "-0" by its sign, as
    // COMPLEX does; the kernels' products drop such parts first (`complex_family::product`).
    complex_shown(site, value, suffix)
}

fn complex_shown(site: &Site<'_>, value: ParsedComplex, suffix: char) -> Step<CalcValue> {
    let text = format_complex_text(value, suffix).map_err(Exit::Error)?;
    let mark = site.number_separators().map_or(".", |(decimal, _)| decimal);
    Ok(text_value(&text.replace('.', mark)))
}

/// IMDIV and IMSUB: operands with different suffixes are #NUM! (IMSUM and IMPRODUCT: #VALUE!; dc-j9k.348).
fn complex_text_num_on_mixed_suffix(
    site: &Site<'_>,
    value: Result<ParsedComplex, WorksheetErrorCode>,
    operands: &[ParsedComplex],
) -> Step<CalcValue> {
    if suffix_from_operands(operands).is_err() {
        return fail(WorksheetErrorCode::Num);
    }
    complex_text(site, value, operands)
}

fn unary_complex(
    site: &Site<'_>,
    a: &[CalcValue],
    kernel: fn(ParsedComplex) -> Result<ParsedComplex, WorksheetErrorCode>,
) -> Step<CalcValue> {
    let z = complex_of(site, 0, &a[0])?;
    complex_text(site, kernel(z), &[z])
}

/// IMSIN and IMCOS admit |re| up to 2^27 - 1 (Touchstone Excel 20625, dc-j9k.449).
fn complex_sine_cosine(
    site: &Site<'_>,
    a: &[CalcValue],
    kernel: fn(ParsedComplex) -> Result<ParsedComplex, WorksheetErrorCode>,
) -> Step<CalcValue> {
    use crate::ported::real_policy::EXCEL_TRIG_MAX_ABS_ARG;
    let z = complex_of(site, 0, &a[0])?;
    if !(z.re.abs() <= EXCEL_TRIG_MAX_ABS_ARG - 1.0) {
        return fail(WorksheetErrorCode::Num);
    }
    complex_text(site, kernel(z), &[z])
}

fn complex_number(
    site: &Site<'_>,
    a: &[CalcValue],
    kernel: fn(ParsedComplex) -> Result<f64, WorksheetErrorCode>,
) -> Step<CalcValue> {
    let z = complex_of(site, 0, &a[0])?;
    let result = kernel(z).map(normalize_zero);
    // Excel's overflow number comes back as itself from IMREAL and IMABS (sweep280, Excel 16.0.20625,
    // G2 = ROUND(2^1023*(2-2^-52),-307): IMREAL(G2) and IMABS(G2) are G2, IMAGINARY(G2) 0).
    if let Ok(n) = result
        && n.is_nan()
        && a[0].is_excel_overflow()
    {
        return Ok(CalcValue::excel_overflow_number(n).expect("a NaN"));
    }
    // IMREAL and IMABS preserve a computed subnormal real component
    // and its magnitude respectively (na4, dc-0nrwp).
    out_with_subnormal(site, result)
}

/// A number DELTA and GESTEP compare: a logical is #VALUE!, a subnormal is kept, and a number past
/// the largest double is the number it is, compared in [`crate::ported::real_policy::value_order`]: past every finite one with
/// its sign, two of them by their size (Excel 16.0.20625, sweep280 money r5 OVR-ENG, E1 =
/// ROUND(8E+307*2,-308), E2 its negative: GESTEP(E1,1) is 1, GESTEP(E2,1) and GESTEP(1,E1) 0,
/// DELTA(E1,1) 0; whole r12 s11 and d1, B2 = ROUND(2^1023*(2-2^-52),-307), B7 the same rounded to
/// -298: DELTA(E1,B2), DELTA(B2,B7) and GESTEP(B7,B2) are 0, GESTEP(B2,B7) and DELTA(E2,E2) 1).
fn compared(site: &Site<'_>, a: &[CalcValue], index: usize) -> Step<f64> {
    super::kit::reject_logical(&a[index])?;
    if a[index].is_excel_overflow() {
        return Ok(a[index].as_number().expect("a stored number"));
    }
    super::kit::num_with_subnormal(site, a, index)
}

/// Every operand of IMSUM and IMPRODUCT in reading order, with its argument index: a direct value,
/// each element of an array, and each cell of a reference in row-major order, a blank cell included.
/// A blank is an operand as a blank single argument is, the complex number 0 (Excel 16.0.20625, sweep280
/// grid: IMPRODUCT(B1:B3,"2-i") with B2 blank and IMPRODUCT(Z1:Z3,"2-i") are "0", as IMPRODUCT(Z1,"2-i")).
/// The cell reader need not visit a blank cell, so a gap in the visited positions stands for one.
fn each_operand(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut crate::call::EvalServices<'_>,
    visit: &mut dyn FnMut(usize, &CalcValue) -> Step<()>,
) -> Step<()> {
    let blank = CalcValue::empty();
    for (index, argument) in a.iter().enumerate() {
        match argument.core_ref() {
            CoreRef::Reference(reference) => {
                // A reference of several areas is #VALUE!, as for every ToolPak function
                // (`calc_catalogue::arguments::toolpak`: `=IMSUM((A1:A2,B1:B3),"4-i")` is #VALUE!);
                // the call applies that before the kernel runs, and this states the same rule.
                let [area] = reference.areas() else {
                    return fail(WorksheetErrorCode::Value);
                };
                let area = *area;
                let cells = super::aggregate::reader(site, sv, index)?;
                let first = area.first();
                let position = |key: crate::value::CellKey| {
                    u64::from(key.row() - first.row()) * u64::from(area.column_count())
                        + u64::from(key.column() - first.column())
                };
                // The position after the last cell visited; a gap before a cell, or after the last,
                // stands for a blank.
                let mut next = 0u64;
                super::aggregate::read_reference(site, cells, reference, index, &mut |_, key, value| {
                    let here = position(key);
                    if here > next {
                        visit(index, &blank)?;
                    }
                    next = here + 1;
                    visit(index, value)
                })?;
                if next < area.cell_count() {
                    visit(index, &blank)?;
                }
            }
            CoreRef::Array(array) => {
                for element in array.iter_row_major() {
                    visit(index, element)?;
                }
            }
            _ => visit(index, argument)?,
        }
    }
    Ok(())
}

/// IMSUM and IMPRODUCT read one operand at a time: unreadable text is #NUM!, a suffix that differs from an
/// earlier one is #VALUE!, then the step; a step that overflows stops the call with `overflow.0` when the
/// operand is a number and `overflow.1` when it is text. The first problem in argument order wins
/// (dc-j9k.334, .335).
fn fold_complexes(
    site: &Site<'_>,
    a: &[CalcValue],
    sv: &mut crate::call::EvalServices<'_>,
    start: ParsedComplex,
    overflow: (WorksheetErrorCode, WorksheetErrorCode),
    step: fn(ParsedComplex, ParsedComplex) -> ParsedComplex,
) -> Step<CalcValue> {
    let mut acc = start;
    let mut suffix = None;
    each_operand(site, a, sv, &mut |index, value| {
        let z = complex_of(site, index, value)?;
        if let Some(ch) = z.suffix {
            match suffix {
                Some(current) if current != ch => return fail(WorksheetErrorCode::Value),
                _ => suffix = Some(ch),
            }
        }
        acc = step(acc, z);
        if !acc.re.is_finite() || !acc.im.is_finite() {
            let text = matches!(value.core_ref(), CoreRef::Text(_));
            return fail(if text { overflow.1 } else { overflow.0 });
        }
        Ok(())
    })?;
    complex_text(site, Ok(acc), &[ParsedComplex::new(0.0, 0.0, suffix)])
}

fn bessel(
    site: &Site<'_>,
    a: &[CalcValue],
    kernel: fn(f64, f64) -> Result<f64, WorksheetErrorCode>,
) -> Step<CalcValue> {
    let [x, n] = read_each(site, a, reject_logical)?.judged()?;
    out(site, kernel(x, n))
}

/// The bit functions read both arguments before either is judged: Excel's number past the largest
/// double is handed on as the NaN it is stored as, so a later argument's error or text decides
/// first, and the kernel then answers #NUM! for it as for any number out of the 48-bit range
/// (Excel 16.0.20625, sweep280 whole r7 bits1, B2 = ROUND(8E+307*2,-308), B3 its negative:
/// BITAND(B2,"x") #VALUE!, BITAND(B2,NA()) #N/A, BITOR(B3,1/0) #DIV/0!, BITXOR(B2,1) #NUM!).
fn bits(
    site: &Site<'_>,
    a: &[CalcValue],
    kernel: fn(f64, f64) -> Result<f64, WorksheetErrorCode>,
) -> Step<CalcValue> {
    let [x, y] = read(site, a)?.stored();
    out(site, kernel(x, y))
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 bin2dec |s, a, sv| { to_decimal(s, a, radix::bin2dec_kernel) }
    2 bin2hex |s, a, sv| { between(s, a, radix::bin2hex_kernel) }
    3 bin2oct |s, a, sv| { between(s, a, radix::bin2oct_kernel) }
    4 dec2bin |s, a, sv| { from_decimal(s, a, radix::dec2bin_kernel) }
    5 dec2hex |s, a, sv| { from_decimal(s, a, radix::dec2hex_kernel) }
    6 dec2oct |s, a, sv| { from_decimal(s, a, radix::dec2oct_kernel) }
    7 hex2bin |s, a, sv| { between(s, a, radix::hex2bin_kernel) }
    8 hex2dec |s, a, sv| { to_decimal(s, a, radix::hex2dec_kernel) }
    9 hex2oct |s, a, sv| { between(s, a, radix::hex2oct_kernel) }
    10 oct2bin |s, a, sv| { between(s, a, radix::oct2bin_kernel) }
    11 oct2dec |s, a, sv| { to_decimal(s, a, radix::oct2dec_kernel) }
    12 oct2hex |s, a, sv| { between(s, a, radix::oct2hex_kernel) }
    20 bitand |s, a, sv| { bits(s, a, k::bitand_fn::bitand_kernel) }
    21 bitor |s, a, sv| { bits(s, a, k::bitor_fn::bitor_kernel) }
    22 bitxor |s, a, sv| { bits(s, a, k::bitxor_fn::bitxor_kernel) }
    23 bitlshift |s, a, sv| {
        bits(s, a, k::bitlshift_fn::bitlshift_kernel)
    }
    24 bitrshift |s, a, sv| {
        bits(s, a, k::bitrshift_fn::bitrshift_kernel)
    }
    30 complex |s, a, sv| {
        // Excel reads the suffix first: an error there propagates, any other bad suffix is #VALUE!,
        // both before a coefficient's own error (dc-j9k.289, .290).
        let suffix = match a.get(2).map(CalcValue::core_ref) {
            None | Some(CoreRef::Missing | CoreRef::Empty) => 'i',
            Some(CoreRef::Error(code)) => return fail(code),
            Some(CoreRef::Text(_)) => match numeral_text(s, a, 2)?.as_str() {
                "" | "i" => 'i',
                "j" => 'j',
                _ => return fail(WorksheetErrorCode::Value),
            },
            Some(_) => return fail(WorksheetErrorCode::Value),
        };
        let [re, im] = read_each(s, a, reject_logical)?.judged()?;
        complex_shown(s, ParsedComplex::new(re, im, None), suffix)
    }
    31 imabs |s, a, sv| { complex_number(s, a, |z| Ok(z.worksheet_abs())) }
    32 imaginary |s, a, sv| { complex_number(s, a, |z| Ok(z.im)) }
    33 imargument |s, a, sv| { complex_number(s, a, |z| z.argument()) }
    34 imreal |s, a, sv| { complex_number(s, a, |z| Ok(z.re)) }
    35 imconjugate |s, a, sv| { unary_complex(s, a, |z| Ok(z.conj())) }
    36 imcos |s, a, sv| { complex_sine_cosine(s, a, ParsedComplex::cos) }
    37 imcosh |s, a, sv| { unary_complex(s, a, |z| Ok(z.cosh())) }
    38 imcot |s, a, sv| { unary_complex(s, a, |z| z.cot()) }
    39 imcsc |s, a, sv| { unary_complex(s, a, |z| z.csc()) }
    40 imcsch |s, a, sv| { unary_complex(s, a, |z| z.csch()) }
    41 imexp |s, a, sv| {
        unary_complex(s, a, |z| {
            // Above |im| 2^27 - 1 both circular factors are the largest double: the result is exp(re) times
            // that, so IMEXP("1-1e9i") overflows to #NUM! (dc-j9k.175) while a small exp(re) does not.
            let result = z.exp();
            if result.re.is_finite() && result.im.is_finite() { Ok(result) } else { Err(WorksheetErrorCode::Num) }
        })
    }
    42 imln |s, a, sv| { unary_complex(s, a, |z| z.ln()) }
    // The real part is LN's times the constant, an x87 product stored to binary64, on and off the axes
    // (Excel 16.0.20625.20108, dc-shqi1: 0+8i .. 0+356i; dc-j9k.176: IMLOG2("0+355i") is
    // 8.47167521439205); a part below the normal range after it is 0 (IMLOG10("1e9-3e-299i") = "9").
    43 imlog10 |s, a, sv| { unary_complex(s, a, |z| z.ln().map(|ln| ln.scaled(std::f64::consts::LOG10_E))) }
    // The constant is the double one unit above LOG2_E, which is 0x3ff7_1547_652b_82fe (sweep280, Excel 16.0.20625,
    // r3/LN1, LN2: 600 of 600 random operands, where LOG2_E held 513, an x87 division by LN 2 538 and
    // FYL2X with the factor 1 519; no form of the constant from its parts was found: last bits).
    44 imlog2 |s, a, sv| { unary_complex(s, a, |z| z.ln().map(|ln| ln.scaled(f64::from_bits(0x3ff7_1547_652b_82ff)))) }
    45 imsec |s, a, sv| { unary_complex(s, a, |z| z.sec()) }
    46 imsech |s, a, sv| { unary_complex(s, a, |z| z.sech()) }
    47 imsin |s, a, sv| { complex_sine_cosine(s, a, ParsedComplex::sin) }
    48 imsinh |s, a, sv| { unary_complex(s, a, |z| Ok(z.sinh())) }
    49 imsqrt |s, a, sv| { unary_complex(s, a, |z| Ok(z.sqrt())) }
    50 imtan |s, a, sv| { unary_complex(s, a, |z| z.tan()) }
    51 imdiv |s, a, sv| {
        let x = complex_of(s, 0, &a[0])?;
        let y = complex_of(s, 1, &a[1])?;
        complex_text_num_on_mixed_suffix(s, x.div(y), &[x, y])
    }
    52 impower |s, a, sv| {
        let z = complex_of(s, 0, &a[0])?;
        reject_logical(&a[1])?;
        // A number past the double range is an exponent past every other: "0" to a positive one is
        // "0", and any other base to a negative one (Excel 16.0.20625, dc-6tn5f, A1 =
        // ROUND(8E+307*2,-308), A2 its negative: IMPOWER("0",A1), IMPOWER("1",A2) and
        // IMPOWER("3+4i",A2) are "0", IMPOWER("0",A2), IMPOWER("0.5",A1) and IMPOWER("i",A1) #NUM!).
        let n = beyond_every_number(num_as_stored(s, a, 1)?);
        complex_text(s, z.power(n), &[z])
    }
    53 imsub |s, a, sv| {
        let x = complex_of(s, 0, &a[0])?;
        let y = complex_of(s, 1, &a[1])?;
        // Each part is the x87 difference stored to binary64, as IMSUM's (Excel 16.0.20625, dc-j9k.739),
        // and a part whose difference is no finite number is 0, whatever the operands (dc-j9k.600;
        // sweep280: IMSUB("9e307+5i","-9e307+2i") is "3i", IMSUB("9e307+1i",-9e307) "i",
        // IMSUB(9e307,-9e307) "0"; with Excel's overflow number G2, IMSUB(G2,1) "0", IMSUB("1+i",G2) "i").
        use crate::ported::excel_numeric::excel_x87_sub;
        let part = |a: f64, b: f64| match excel_x87_sub(a, b) {
            d if !d.is_finite() => 0.0,
            d => d,
        };
        let difference = ParsedComplex::new(part(x.re, y.re), part(x.im, y.im), None);
        complex_text_num_on_mixed_suffix(s, Ok(difference), &[x, y])
    }
    // Every part is the x87 sum stored to binary64, RN53(RN64(running + argument)) (Live Excel
    // 16.0.20625.20108, dc-j9k.336/.642: 2,036 of 2,036 recorded sums). A sum that overflows is #NUM!
    // when a number is added and #VALUE! when text is (sweep280: IMSUM(9e307,"9e307") #VALUE!,
    // IMSUM("9e307",9e307) and IMSUM(9e307,9e307,#N/A) #NUM!).
    54 imsum |s, a, sv| {
        use crate::ported::excel_numeric::excel_x87_add;
        let overflow = (WorksheetErrorCode::Num, WorksheetErrorCode::Value);
        fold_complexes(s, a, sv, ParsedComplex::new(0.0, 0.0, None), overflow, |acc, z| {
            ParsedComplex::new(excel_x87_add(acc.re, z.re), excel_x87_add(acc.im, z.im), None)
        })
    }
    // An overflowing step is #VALUE! whatever the operand (dc-j9k.339-.347; sweep280: IMPRODUCT(9e307,2)
    // and IMPRODUCT("9e307",2) #VALUE!); each step is the complex product ([`ParsedComplex::mul`]).
    55 improduct |s, a, sv| {
        let overflow = (WorksheetErrorCode::Value, WorksheetErrorCode::Value);
        fold_complexes(s, a, sv, ParsedComplex::new(1.0, 0.0, None), overflow, |acc, z| acc.mul(z))
    }
    60 besseli |s, a, sv| { bessel(s, a, k::bessel::besseli_kernel) }
    61 besselj |s, a, sv| { bessel(s, a, k::bessel::besselj_kernel) }
    62 besselk |s, a, sv| { bessel(s, a, k::bessel::besselk_kernel) }
    63 bessely |s, a, sv| { bessel(s, a, k::bessel::bessely_kernel) }
    70 delta |s, a, sv| {
        // Excel reads the second scalar before the first, including conversion errors.
        let y = if given(a, 1) { compared(s, a, 1)? } else { 0.0 };
        let x = compared(s, a, 0)?;
        out(s, k::delta_fn::delta_kernel(x, y))
    }
    71 gestep |s, a, sv| {
        let step = if given(a, 1) { compared(s, a, 1)? } else { 0.0 };
        let x = compared(s, a, 0)?;
        out(s, k::gestep_fn::gestep_kernel(x, step))
    }
    72 convert |s, a, sv| {
        // Arguments are read in order: the number first, then an error or a logical stops at its own
        // unit's position, before either unit is looked up (Excel 20625, dc-j9k.556: `CONVERT(1,TRUE,#N/A)`
        // #VALUE!, `CONVERT(1,#N/A,TRUE)` #N/A, `CONVERT(1,"abc",#N/A)` #N/A; sweep280:
        // `CONVERT("abc",#N/A,"m")` #VALUE!).
        super::kit::reject_logical(&a[0])?;
        // Excel's overflow number reaches the kernel as the NaN it is stored as.
        let overflow = a[0].is_excel_overflow();
        let x = if overflow { a[0].as_number().expect("a stored number") } else { num(s, a, 0)? };
        for value in &a[1..3] {
            if let Some(code) = value.as_error() {
                return fail(code);
            }
            super::kit::reject_logical(value)?;
        }
        // A unit is looked up by its characters: half a surrogate pair is a character (U+FFFD here)
        // that no unit name holds, so that unit is #N/A (Excel 16.0.20625, sweep280 B04, K13 =
        // MIDB(UNICHAR(128512),1,1): CONVERT(1,K13,"m") is #N/A).
        let from = super::kit::text_arg(s, a, 1)?.to_string_lossy();
        let to = super::kit::text_arg(s, a, 2)?.to_string_lossy();
        match k::misc_conversion_family::convert_kernel(x, &from, &to) {
            Ok(n) if overflow => Ok(CalcValue::excel_overflow_number(n).expect("the overflow number unchanged")),
            result => out_with_subnormal(s, result),
        }
    }
}
