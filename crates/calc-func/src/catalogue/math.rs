//! The math and trigonometry family fragment ported from OxFunc (functions/ at 6fca3518): the
//! circular and hyperbolic functions and their inverses, exponentials and logarithms, roots,
//! factorials and combinatorics, GCD and LCM, the numeral-system conversions, the paired sums of
//! squares, SERIESSUM and the matrix functions. The numeric kernels are OxFunc's, in
//! [`crate::ported`]; arguments are read by worksheet coercion ([`super::kit`]).
//!
//! POWER is the `^` operator's rule ([`super::arithmetic::raise`]).

use super::arithmetic::lotus_zeroed;
use super::kit::{
    Grid, Read, fail, given, num, num_as_stored, num_with_subnormal, out, out_matrix, out_text,
    out_flushing_subnormal, out_with_subnormal, read, read_given, reject_logical, arrays_first,
};
use crate::kernel::{Exit, Site, Step};
use crate::ported::real_policy::ExcelRealPolicy;
use crate::ported::{self as k};
use crate::value::{CalcValue, CoreRef, WorksheetErrorCode};

/// F1's families take codes from 100 up, clear of the other lanes' families.
use calc_catalogue::ported::math::{CODE, ENTRIES as DECLARATIONS};

/// A one-argument kernel whose raw result Excel publishes under `policy`.
fn raw(
    site: &Site<'_>,
    a: &[CalcValue],
    policy: ExcelRealPolicy,
    kernel: fn(f64) -> f64,
) -> Step<CalcValue> {
    let x = num(site, a, 0)?;
    // The software x87 takes a step for each bit of an argument past its range.
    out(site, policy.check_arg(x).and_then(|()| policy.publish(x, kernel(x))))
}

/// SIN, TAN and ATAN round to the input throughout the subnormal range.
/// Excel preserves both signs in cells and nested calls (dc-vs2xl.3).
fn raw_with_subnormal_identity(
    site: &Site<'_>,
    a: &[CalcValue],
    policy: ExcelRealPolicy,
    kernel: fn(f64) -> f64,
) -> Step<CalcValue> {
    match a[0].core_ref() {
        CoreRef::Number(x) if x.is_subnormal() => Ok(CalcValue::number(x)),
        _ => raw(site, a, policy, kernel),
    }
}

/// A one-argument kernel that publishes its own result.
fn unary(
    site: &Site<'_>,
    a: &[CalcValue],
    kernel: fn(f64) -> Result<f64, WorksheetErrorCode>,
) -> Step<CalcValue> {
    let x = num(site, a, 0)?;
    out(site, kernel(x))
}

/// The argument of a reciprocal function (ACOT, ACOTH, COT, COTH, CSC, CSCH, SEC, SECH): Excel's
/// number past the largest double is handed on to the kernel as the NaN it is stored as, which no
/// comparison holds for. So the circular three's argument limit refuses it and ACOT's angle is no
/// number (#NUM!), while COTH's saturated sign is neither 1 nor -1 and the stored reciprocals of
/// CSCH, SECH and ACOTH are no normal number: each of those four is 0 (Excel 16.0.20625, sweep280
/// money r5 OVR-TRIG and whole r4 hyp1, E1 = ROUND(8E+307*2,-308) and E2 its negative: COTH, CSCH,
/// SECH and ACOTH of E1 and of E2 are 0, 1/SECH(E1) #DIV/0!, COT, CSC, SEC and ACOT #NUM!).
fn reciprocal_argument(site: &Site<'_>, a: &[CalcValue]) -> Step<f64> {
    num_as_stored(site, a, 0)
}

/// A reciprocal kernel that divides by its argument `x` (ACOT, COT, CSC, CSCH): a subnormal
/// argument (or that argument's sine or tangent, equal to it) is a divisor Excel answers #DIV/0!
/// for, the least and largest subnormal of either sign (16.0.20625.20142, na5 sweep1;
/// NUM.SUBNORMAL.DIVISOR). COTH flushes subnormals to +0 with `excel_underflow_to_zero`.
fn divides(
    site: &Site<'_>,
    x: f64,
    kernel: fn(f64) -> Result<f64, WorksheetErrorCode>,
) -> Step<CalcValue> {
    if x.is_subnormal() {
        return Err(Exit::Error(WorksheetErrorCode::Div0));
    }
    out(site, kernel(x))
}

/// A function worked out through one reciprocal, given its argument `x` read: inside its argument
/// `limit` (the circular functions' 2^27), its reciprocal is 0 while the floating-point status is
/// raised, and the function is then `with_zero`, its form's value with that reciprocal 0
/// ([`crate::float_status::reciprocal_is_zero`]); otherwise `work` works it out.
fn reciprocal_form(
    site: &Site<'_>,
    services: &crate::call::EvalServices<'_>,
    x: f64,
    limit: ExcelRealPolicy,
    with_zero: f64,
    work: impl FnOnce(f64) -> Step<CalcValue>,
) -> Step<CalcValue> {
    limit.check_arg(x).map_err(Exit::Error)?;
    if crate::float_status::reciprocal_is_zero(services) {
        return site.number(with_zero);
    }
    work(x)
}

/// COMBIN, COMBINA, PERMUT and PERMUTATIONA: both arguments are read before either is judged, so
/// Excel's number past the largest double is handed on as the NaN it is stored as and a later
/// argument's error or text decides first; the kernel then answers #NUM! for it, as for any count
/// out of its domain (Excel 16.0.20625, sweep280 cfr2 N03 and whole r7 int1, B2 =
/// ROUND(8E+307*2,-308), B3 its negative: COMBIN(B2,NA()), COMBINA(B2,NA()), PERMUT(B2,NA()) and
/// PERMUTATIONA(B2,NA()) are #N/A, COMBIN(B2,"text") and PERMUT(B2,"x") #VALUE!, PERMUT(B3,1/0)
/// #DIV/0!, PERMUT(B2,0), PERMUT(5,B2) and PERMUTATIONA(1,B2) #NUM!).
fn counting(
    site: &Site<'_>,
    a: &[CalcValue],
    kernel: fn(f64, f64) -> Result<f64, WorksheetErrorCode>,
) -> Step<CalcValue> {
    let [n, k] = read(site, a)?.stored();
    out(site, kernel(n, k))
}

// 3-D positions: dc-10y, Excel 16.0.20430, 2026-10-25; catalogue oracle ThreeD sheet.
ported_shared_family! {
    code: CODE;
    declarations: DECLARATIONS;
    1 acos |s, a, sv| { unary(s, a, k::acos::acos_kernel) }
    2 acosh |s, a, sv| { unary(s, a, k::acosh::acosh_kernel) }
    3 acot |s, a, sv| { divides(s, reciprocal_argument(s, a)?, k::acot::acot_kernel) }
    4 acoth |s, a, sv| { out(s, k::acoth::acoth_kernel(reciprocal_argument(s, a)?)) }
    5 asin |s, a, sv| { unary(s, a, k::asin::asin_kernel) }
    // Every subnormal rounds the ASINH identity to LN(1), hence positive zero.
    6 asinh |s, a, sv| { out(s, k::asinh::asinh_kernel(num_with_subnormal(s, a, 0)?)) }
    7 atan |s, a, sv| {
        raw_with_subnormal_identity(s, a, ExcelRealPolicy::PASS, k::atan::atan_kernel)
    }
    8 atan2 |s, a, sv| {
        // Excel's overflow number reaches the kernel as the NaN it is stored as.
        let coordinate = |index: usize| match a[index].as_number() {
            Some(n) if a[index].is_excel_overflow() => Ok(n),
            _ => num_with_subnormal(s, a, index),
        };
        let x = coordinate(0)?;
        let y = coordinate(1)?;
        out(s, k::atan2::atan2_kernel(x, y))
    }
    // A computed subnormal is returned as it is (Excel 16.0.20625, na5 sweep1).
    9 atanh |s, a, sv| {
        out_with_subnormal(s, k::atanh::atanh_kernel(num_with_subnormal(s, a, 0)?))
    }
    10 cos |s, a, sv| {
        raw(s, a, ExcelRealPolicy::CIRCULAR_TRIG, k::cos::cos_kernel)
    }
    11 cosh |s, a, sv| {
        raw(s, a, ExcelRealPolicy::FINITE, k::cosh::cosh_kernel)
    }
    12 cot |s, a, sv| {
        reciprocal_form(s, sv, reciprocal_argument(s, a)?, ExcelRealPolicy::CIRCULAR_TRIG, 0.0, |x| {
            divides(s, x, k::cot::cot_kernel)
        })
    }
    // COTH takes the reciprocal of its odd hyperbolic ratio: with e^-|x| zeroed under a raised
    // floating-point status it is the argument's sign, a subnormal's too, 1 at 0, and Excel's
    // overflow number (handed on as NaN) gives 0 via compared_sign (fx-fn-99s-2, fx-fn-99s-3,
    // fx-fn-nfx7-3; Excel 16.0.20625.20232, dc-51lkt: -1 at nine negative subnormals from -2^-1074 to
    // -7/8 2^-1022). With the status clear a subnormal argument is a zero divisor, #DIV/0!.
    13 coth |s, a, sv| {
        let x = reciprocal_argument(s, a)?;
        let with_zero = if x == 0.0 {
            1.0
        } else {
            k::real_policy::compared_sign(x)
        };
        reciprocal_form(s, sv, x, ExcelRealPolicy::PASS, with_zero, |x| {
            out(s, k::coth::coth_kernel(k::real_policy::excel_underflow_to_zero(x)))
        })
    }
    14 csc |s, a, sv| {
        reciprocal_form(s, sv, reciprocal_argument(s, a)?, ExcelRealPolicy::CIRCULAR_TRIG, 0.0, |x| {
            divides(s, x, k::csc::csc_kernel)
        })
    }
    15 csch |s, a, sv| {
        reciprocal_form(s, sv, reciprocal_argument(s, a)?, ExcelRealPolicy::PASS, 0.0, |x| {
            divides(s, x, k::csch::csch_kernel)
        })
    }
    16 sec |s, a, sv| {
        reciprocal_form(s, sv, reciprocal_argument(s, a)?, ExcelRealPolicy::CIRCULAR_TRIG, 0.0, |x| {
            out(s, k::sec::sec_kernel(x))
        })
    }
    17 sech |s, a, sv| {
        reciprocal_form(s, sv, reciprocal_argument(s, a)?, ExcelRealPolicy::PASS, 0.0, |x| {
            out(s, k::sech::sech_kernel(x))
        })
    }
    18 sin |s, a, sv| {
        let zeroed = lotus_zeroed(a, sv);
        let a = zeroed.as_deref().unwrap_or(a);
        raw_with_subnormal_identity(s, a, ExcelRealPolicy::CIRCULAR_TRIG, k::sin::sin_kernel)
    }
    // A subnormal result (from a subnormal argument) is +0 (na5 sweep1).
    19 sinh |s, a, sv| {
        let x = num(s, a, 0)?;
        out_flushing_subnormal(s, ExcelRealPolicy::FINITE.publish(x, k::sinh::sinh_kernel(x)))
    }
    20 tan |s, a, sv| {
        raw_with_subnormal_identity(s, a, ExcelRealPolicy::CIRCULAR_TRIG, k::tan::tan_kernel)
    }
    // TANH is SINH/COSH, odd: taken on |x| and given x's sign, with its reciprocal e^-|x| 0 it is
    // (e^|x| - 0)/(e^|x| + 0) with that sign, 1 for 0. A subnormal result (from a subnormal
    // argument) is +0 (na5 sweep1).
    21 tanh |s, a, sv| {
        let x = num(s, a, 0)?;
        let sign = if x < 0.0 { -1.0 } else { 1.0 };
        reciprocal_form(s, sv, x, ExcelRealPolicy::PASS, sign, |x| {
            out_flushing_subnormal(s, ExcelRealPolicy::SATURATE_SIGN.publish(x, k::tanh::tanh_kernel(x)))
        })
    }
    22 degrees |s, a, sv| {
        let x = num_with_subnormal(s, a, 0)?;
        let result = k::degrees::degrees_kernel(x);
        out(s, ExcelRealPolicy::FINITE.publish(x, if result.is_subnormal() { 0.0 } else { result }))
    }
    23 radians |s, a, sv| {
        let x = num_with_subnormal(s, a, 0)?;
        out(s, ExcelRealPolicy::PASS.publish(x, k::radians::radians_kernel(x)))
    }
    24 pi |s, a, sv| { s.number(std::f64::consts::PI) }
    25 exp |s, a, sv| {
        let zeroed = lotus_zeroed(a, sv);
        let a = zeroed.as_deref().unwrap_or(a);
        let x = num(s, a, 0)?;
        out_with_subnormal(s, ExcelRealPolicy::FINITE.publish(x, k::exp_fn::exp_kernel(x)))
    }
    26 ln |s, a, sv| {
        let zeroed = lotus_zeroed(a, sv);
        unary(s, zeroed.as_deref().unwrap_or(a), k::ln_fn::ln_kernel)
    }
    27 log |s, a, sv| {
        // Omitting the base selects the decimal logarithm; a base left empty is 0.
        if a.len() == 1 {
            unary(s, a, k::log10_fn::log10_kernel)
        } else {
            let [x, base] = read(s, a)?.judged()?;
            out(s, k::log_fn::log_kernel(x, base))
        }
    }
    28 log10 |s, a, sv| { unary(s, a, k::log10_fn::log10_kernel) }
    29 sqrt |s, a, sv| {
        // On a sheet with the Lotus evaluation option a text is 0 here, as in SIN, EXP, LN and POWER (Excel
        // 16.0.20625.20232, 2026-12-24: `SQRT("")` 0, `EXP("5")` 1, `LN("5")` #NUM!). The others here were not asked.
        let zeroed = lotus_zeroed(a, sv);
        out(s, k::sqrt_fn::sqrt_kernel(num_with_subnormal(s, zeroed.as_deref().unwrap_or(a), 0)?))
    }
    30 sqrtpi |s, a, sv| {
        reject_logical(&a[0])?;
        out(s, k::sqrtpi::sqrtpi_kernel(num_with_subnormal(s, a, 0)?))
    }
    31 power |s, a, sv| {
        let zeroed = lotus_zeroed(a, sv);
        let a = zeroed.as_deref().unwrap_or(a);
        let x = super::arithmetic::power_operand(s, a, 0)?;
        let y = super::arithmetic::power_operand(s, a, 1)?;
        // A negative power meets a criterion's raised floating-point status as the operator's does;
        // POWER is checked there otherwise, and a formula's status it passes over (sweep280 lookup
        // r11 P4, P7; [`crate::float_status::negative_power`]).
        if y < 0.0 {
            return crate::float_status::negative_power(sv, false, super::arithmetic::power_value(s, x, y));
        }
        super::arithmetic::power_value(s, x, y)
    }
    32 fact |s, a, sv| { unary(s, a, k::fact::fact_kernel) }
    33 factdouble |s, a, sv| {
        reject_logical(&a[0])?;
        unary(s, a, k::factdouble::factdouble_kernel)
    }
    34 combin |s, a, sv| { counting(s, a, k::combin::combin_kernel) }
    35 combina |s, a, sv| { counting(s, a, k::combina::combina_kernel) }
    36 permut |s, a, sv| { counting(s, a, k::permut_fn::permut_kernel) }
    37 permutationa |s, a, sv| {
        let [n, k] = read(s, a)?.stored();
        out(s, k::permutationa_fn::permutationa_kernel(n, k))
    }
    38 gcd |s, a, sv| {
        let items = integer_groups(s, a, sv)?;
        s.number(k::gcd_fn::gcd_kernel(&items))
    }
    39 lcm |s, a, sv| {
        let items = integer_groups(s, a, sv)?;
        out(s, k::lcm_fn::lcm_kernel(&items))
    }
    40 multinomial |s, a, sv| {
        // Admission runs across every value before the numeric domain is checked.
        // Held blank cells are skipped; logicals are rejected in every origin.
        let mut numbers = Vec::new();
        super::aggregate::each_value(s, a, sv, &mut |index, origin, value| {
            if origin != super::aggregate::Origin::Direct && matches!(value.core_ref(), CoreRef::Empty) {
                return Ok(());
            }
            reject_logical(value)?;
            numbers.push(super::kit::value_as_stored(s, index, value)?);
            Ok(())
        })?;
        // Scalar blank-cell references have no numeric argument. A blank
        // multi-cell range instead supplies the empty collection, whose
        // multinomial is one.
        if numbers.is_empty()
            && !a.is_empty()
            && a.iter().all(|arg| matches!(arg.core_ref(), CoreRef::Reference(reference)
                if matches!(reference.areas(), [area] if area.cell_count() == 1)))
        {
            return fail(WorksheetErrorCode::Value);
        }
        let mut items = Vec::with_capacity(numbers.len());
        for n in numbers {
            // One past the double range counts as above 0 or below it by its sign.
            if n < 0.0 || n.is_nan() && n.is_sign_negative() {
                return fail(WorksheetErrorCode::Num);
            }
            items.push((!n.is_nan()).then(|| n.trunc() as i64));
        }
        out(s, k::multinomial::multinomial_of_groups(&items))
    }
    41 arabic |s, a, sv| {
        // The kernel reads the code units; half a surrogate pair is no numeral (kit::numeral_text).
        out(s, k::arabic_fn::arabic_kernel(&super::kit::text_arg(s, a, 0)?))
    }
    42 roman |s, a, sv| {
        let n = s.whole_number_argument(0, &a[0])?;
        let form = match a.get(1).map(CalcValue::core_ref) {
            None | Some(CoreRef::Missing | CoreRef::Empty | CoreRef::Logical(true)) => 0,
            Some(CoreRef::Logical(false)) => 4,
            Some(_) => {
                let f = s.whole_number_argument(1, &a[1])?.trunc();
                if !(0.0..=4.0).contains(&f) {
                    return fail(WorksheetErrorCode::Value);
                }
                f as i32
            }
        };
        out_text(k::roman_fn::roman_kernel(n, form))
    }
    43 base |s, a, sv| {
        let numbers = read(s, a)?;
        let min_length = given(a, 2).then(|| read_given(s, a, 2, [0.0])).transpose()?;
        let [n, radix] = numbers.judged()?;
        let min_length = min_length.map(Read::judged).transpose()?.map(|[length]| length);
        out_text(k::base_fn::base_kernel(n, radix, min_length))
    }
    44 decimal |s, a, sv| {
        // The text is read before the radix: one longer than 255 UTF-16 units, leading spaces and
        // zeros included, is #VALUE! whatever the radix (Excel 16.0.20625, cfr2
        // 02-reading-text-as-numbers: DECIMAL(REPT("1",256),1) and DECIMAL(REPT("1",256),1/0) are
        // #VALUE!). A lone surrogate is no digit (DECIMAL of either half of U+1F600 alone is #NUM!).
        let t = super::kit::text_arg(s, a, 0)?;
        if t.len_utf16_code_units() > 255 {
            return fail(WorksheetErrorCode::Value);
        }
        let radix = num(s, a, 1)?;
        out(s, k::decimal_fn::decimal_kernel(&String::from_utf16_lossy(t.utf16_code_units()), radix))
    }
    45 seriessum |s, a, sv| {
        // x, n and m are each read as a value, logicals refused: Excel's overflow number is the NaN
        // it is stored as, which the power then judges, so a later argument's error comes first and
        // a zero power of it is 1 (Excel 16.0.20625, cfr2 S11, B1 = ROUND(8E+307*2,-308):
        // SERIESSUM(B1,NA(),1,1) is #N/A, SERIESSUM(B1,0,1,1) 1, SERIESSUM(G2,1,1,1) #NUM!). The step
        // m is first used after the first term (G2 = ROUND(2^1023*(2-2^-52),-307):
        // SERIESSUM(1,1,G2,1) is 1, SERIESSUM(2,1,G2,{1,1}) #NUM!).
        let read = |index: usize| -> Step<f64> {
            reject_logical(&a[index])?;
            super::kit::value_as_stored(s, index, &a[index])
        };
        let x = read(0)?;
        let mut exponent = read(1)?;
        let m = read(2)?;
        // The coefficients are one value read as a number (a cell of its own too: "5" there is 5, TRUE
        // and "" are #VALUE!), or the numbers of an array or a larger reference in row-major order: a
        // blank cell is skipped, so the next coefficient takes its power, and any other value, numeric
        // text included, is #VALUE! (Excel 16.0.20625, sweep280: with B2 blank, SERIESSUM(2,0,1,B1:B3)
        // is B1 + 2 B3; SERIESSUM(2,0,1,{1,"5",3}) and {"5"} are #VALUE!; an error is its own).
        let one_cell = matches!(a[3].core_ref(), CoreRef::Reference(r) if matches!(r.areas(), [area] if area.cell_count() == 1));
        // The reading ends at the first coefficient that is no number (CellReading::InTurn).
        let coefficients = super::kit::grid_until(s, a, 3, sv, &mut |cell| {
            !one_cell && !matches!(cell.core_ref(), CoreRef::Number(_) | CoreRef::Empty)
        })?;
        let held = coefficients.held && !one_cell;
        let mut sum = 0.0;
        for cell in &coefficients.cells {
            let c = match cell.core_ref() {
                _ if !held => {
                    reject_logical(cell)?;
                    s.number_argument(3, cell)?
                }
                CoreRef::Number(c) => c,
                CoreRef::Empty => continue,
                CoreRef::Error(code) => return fail(code),
                _ => return fail(WorksheetErrorCode::Value),
            };
            if !exponent.is_finite() {
                return fail(WorksheetErrorCode::Num);
            }
            // SERIESSUM shares the integer power graph but discards a
            // fractional power of a negative base. It does not accept POWER's
            // odd-root extension. The power is evaluated even for a zero coefficient.
            // A zero power of a nonzero base is 1, a subnormal base too, where POWER answers
            // #NUM! below 2^-1026 (dc-hlpbw, Excel 16.0.20625, Touchstone 2026-12-12:
            // SERIESSUM(2^-1074,0,0,{1,2}) is 3, POWER(2^-1074,0) and SERIESSUM(0,0,1,{1,2}) #NUM!).
            let power = if exponent == 0.0 && x != 0.0 {
                1.0
            } else if x < 0.0 && exponent.fract() != 0.0 {
                0.0
            } else {
                k::power_fn::power_kernel(x, exponent).map_err(|_| Exit::Error(WorksheetErrorCode::Num))?
            };
            // The kernel's power keeps a fractional power below the normal range; the stored
            // coefficient product is +0 when it is below the normal range (Excel 16.0.20625,
            // dc-j9k.834: 1 * x^(1 + 2^-44) is 0 at x = 2^-1022 while 2 * x^(1 + 1e-7) is kept).
            let term = k::excel_numeric::excel_x87_mul(c, power);
            // The running sum is an x87 addition stored to binary64 (Excel 16.0.20625, lane fxd1
            // 2026-12-11: sweep rows of dc-usw5d, 1 ulp with a binary64 sum).
            sum = k::excel_numeric::excel_x87_add(sum, if term.is_subnormal() { 0.0 } else { term });
            // A sum that is no finite number is #NUM! at once, before a later text or logical, an
            // error anywhere having come first: a coefficient past the double range makes its term
            // a NaN, and a stored sum past the range is infinite (Excel 16.0.20625, sweep280 stats
            // overflow, B1 = ROUND(8E+307*2,-308): `=SERIESSUM(2,0,1,VSTACK(B1,"x",2))` and
            // `=SERIESSUM(2,0,1,VSTACK(B1,TRUE))` are #NUM!, `=SERIESSUM(2,0,1,VSTACK("x",B1))`
            // #VALUE!, `=SERIESSUM(2,0,1,VSTACK(1,B1,NA()))` #N/A; cfr2 S11:
            // `=SERIESSUM(1,0,1,{9E+307,9E+307,"x"})` #NUM!).
            if !sum.is_finite() {
                return fail(WorksheetErrorCode::Num);
            }
            // Excel stores the PC64 addition before evaluating the next power (dc-j9k.468).
            exponent = k::excel_numeric::excel_x87_add(exponent, m);
        }
        // The sum keeps a result below the normal range, as SUM's does (Excel 16.0.20625, sweep280
        // 10-elementary: `=SERIESSUM(1,0,1,B3:B4)` over 1.5*2^-1022 and -2^-1022 is
        // 0x0008000000000000).
        out_with_subnormal(s, Ok(sum))
    }
    46 sumx2my2 |s, a, sv| {
        // Excel 16.0.20625 (fz9; 6,000 random rows each, 6,000 exact against 5,993 plain for SUMX2MY2 and 5,997 plain for SUMX2PY2): each square, the difference
        // and the running sum are x87 double-rounded.
        sum_pairwise(s, a, sv, |x, y| {
            k::excel_numeric::excel_x87_sub(stored_square(x), stored_square(y))
        })
    }
    47 sumx2py2 |s, a, sv| {
        sum_pairwise(s, a, sv, |x, y| {
            k::excel_numeric::excel_x87_add(stored_square(x), stored_square(y))
        })
    }
    48 sumxmy2 |s, a, sv| {
        // Excel 16.0.20625 (fuzz dc-j9k.805; 12,000 random rows, 12,000 exact against 11,996 plain): the difference, the
        // square and the running sum are each stored through the x87 double rounding.
        sum_pairwise(s, a, sv, |x, y| {
            let d = k::excel_numeric::excel_x87_sub(x, y);
            stored_square(d)
        })
    }
    49 mdeterm |s, a, sv| {
        arrays_first(s, a, &[0], sv)?;
        let m = matrix(s, a, 0, sv)?;
        // A determinant that is no number is the one cell of a 1 by 1 matrix as it is, however
        // the cell reaches the argument: every product of pivots that is not finite is #NUM! in
        // the kernel. MDETERM is checked against the floating-point status
        // ([`crate::float_status`]), so a number past the double range that an operator in the
        // formula negated is #NUM!, given directly or in an array, while one read from a cell or
        // copied is the number (Excel 16.0.20625, sweep280 stats r13 ov1, A1 =
        // ROUND(8E+307*2,-308), B2 = =-A1: `=MDETERM(VSTACK(A1))`, `=MDETERM(VSTACK(+A1))`,
        // `=MDETERM(VSTACK(ABS(A1)))`, `=MDETERM(B2)` and `=MDETERM(VSTACK(B2))` are the number,
        // `=MDETERM(VSTACK(-A1))`, `=MDETERM(VSTACK(--A1))` and `=MDETERM(VSTACK(LET(x,-A1,x)))`
        // #NUM!; r4 negov2 and r8 mem1, mem2: `=MDETERM(-E1)` #NUM!, `=MDETERM(E1)` and
        // `=MDETERM(+E1)` the number).
        super::kit::out_chosen(s, k::matrix_family::determinant_kernel(&m).map_err(Exit::Error)?)
    }
    // R26 legacy INDEX(MINVERSE(CHOOSE(...))) retains the two-column matrix.
    50 minverse |s, a, sv| {
        arrays_first(s, a, &[0], sv)?;
        let m = matrix(s, a, 0, sv)?;
        let inverse = k::matrix_family::inverse_kernel(&m).map_err(Exit::Error)?;
        out_matrix(s, &inverse)
    }
    51 mmult |s, a, sv| {
        arrays_first(s, a, &[0, 1], sv)?;
        let left = matrix(s, a, 0, sv)?;
        let right = matrix(s, a, 1, sv)?;
        let product = k::matrix_family::mmult_kernel(&left, &right).map_err(Exit::Error)?;
        // A cell below the normal range is published as it is (see matrix_family's sums).
        let mut rows = Vec::with_capacity(product.len());
        for row in product {
            rows.push(row.into_iter().map(|n| out_with_subnormal(s, Ok(n))).collect::<Step<Vec<_>>>()?);
        }
        crate::value::CalcArray::from_rows(rows).map(CalcValue::array).ok_or_else(|| s.not_modelled(None))
    }
    // The identity matrix of the truncated size: a size below 1 is #VALUE! (Excel 16.0.20625,
    // cfr2 S20 and N03: `=MUNIT(0)`, `=MUNIT(-1)`, `=MUNIT(1-1E-10)`, `=MUNIT(1-2^-23)` and
    // `=MUNIT(FALSE)` #VALUE!, `=MUNIT(2-1E-10)` 1, `=MUNIT("2.9")` 2 by 2). Excel has no upper
    // bound of its own: `=ROWS(MUNIT(4097))` is 4097, and a size it cannot hold, a number past
    // the double range among them, leaves the cell uncalculated (`=MUNIT(1048576)`,
    // `=MUNIT(~1E+197)` and `=ROWS(MUNIT(VSTACK(E1,1)))` with E1 = ROUND(8E+307*2,-308) give no
    // value). So the size is read as it is stored, and one whose matrix exceeds the cells this
    // engine holds in memory ([`super::kit::BUILT_LIMIT`]) is refused, there being no value.
    52 munit |s, a, sv| {
        let n = num_as_stored(s, a, 0)?.trunc();
        if n < 1.0 {
            return fail(WorksheetErrorCode::Value);
        }
        if !(n * n <= super::kit::BUILT_LIMIT as f64) {
            return Err(s.not_modelled(Some(0)));
        }
        let size = n as usize;
        let cells = (0..size * size)
            .map(|i| CalcValue::number(if i % (size + 1) == 0 { 1.0 } else { 0.0 }))
            .collect();
        crate::value::CalcArray::new(crate::value::ArrayShape { rows: size, cols: size }, cells)
            .map(CalcValue::array)
            .ok_or_else(|| s.not_modelled(None))
    }
}

/// GCD's and LCM's integers: each argument's numbers (a held logical is #VALUE! and a blank cell
/// of a multi-cell argument is 0, as is a blank value that is no reference: Excel 16.0.20729, engine cases
/// ms-countgrid-*, `=LCM(6,VSTACK(A1))` and `=LCM(6,IFERROR(A1,0))` of a blank A1 are 0, `=LCM(6,A1)` 6), each at least 0 and at most 2^53, truncated. An omitted first
/// argument is #N/A and a later one is passed over before the kernel runs (ToolPak arguments,
/// `crate::call`).
fn integer_groups(
    site: &Site<'_>,
    a: &[CalcValue],
    services: &mut crate::call::EvalServices<'_>,
) -> Step<Vec<i64>> {
    let mut numbers = Vec::new();
    let mut any = false;
    for index in 0..a.len() {
        // The reading ends at the first cell that is no number, as below (CellReading::InTurn).
        let Grid { cells, .. } = super::kit::grid_until(site, a, index, services, &mut |cell| {
            matches!(cell.core_ref(), CoreRef::Logical(_))
                || !matches!(cell.core_ref(), CoreRef::Empty | CoreRef::Missing)
                    && super::kit::value_as_stored(site, index, cell).is_err()
        })?;
        let counts = cells.len() > 1 || !matches!(a[index].core_ref(), CoreRef::Reference(_) | CoreRef::Missing);
        for cell in &cells {
            match cell.core_ref() {
                CoreRef::Empty | CoreRef::Missing => {
                    if counts {
                        numbers.push(0.0);
                        any = true;
                    }
                }
                CoreRef::Logical(_) => return fail(WorksheetErrorCode::Value),
                _ => {
                    numbers.push(super::kit::value_as_stored(site, index, cell)?);
                    any = true;
                }
            }
        }
    }
    if !any {
        return fail(WorksheetErrorCode::Value);
    }
    if numbers
        .iter()
        .any(|n| !n.is_finite() || *n < 0.0 || *n > k::gcd_lcm_common::GCD_LCM_LIMIT)
    {
        return fail(WorksheetErrorCode::Num);
    }
    Ok(numbers.into_iter().map(|n| n.trunc() as i64).collect())
}

/// The three SUMX functions store each square as a product is stored, a subnormal one as +0.
/// Subtracting two normal squares can still give a subnormal result (dc-jkw0c).
fn stored_square(value: f64) -> f64 {
    k::real_policy::excel_stored_mul(value, value)
}

/// SUMX2MY2, SUMX2PY2 and SUMXMY2: `term` summed over the positions where both arguments hold a
/// number. An argument without numbers gives #DIV/0!, but disjoint numeric
/// positions give the empty sum, zero (dc-kjhp9).
fn sum_pairwise(
    site: &Site<'_>,
    a: &[CalcValue],
    services: &mut crate::call::EvalServices<'_>,
    term: fn(f64, f64) -> f64,
) -> Step<CalcValue> {
    arrays_first(site, a, &[0, 1], services)?;
    // Arguments of different cell counts are #N/A before an error cell of either is read (Excel
    // 16.0.20527 through Touchstone, 2026-11-16: `=SUMX2PY2({#VALUE!;1},{1;2;3})`,
    // `=SUMX2MY2({#NUM!;1},{1;2;3})` and `=SUMXMY2({#DIV/0!;1},{1;2;3})` are #N/A). The shapes
    // may differ: the cells pair in row-major order when the counts agree (dc-j9k.313, .328, .331:
    // a 2 by 2 range against a column of four).
    // The first argument is read before the second, which an error in it leaves unread
    // (CellReading::InTurn).
    if super::kit::cell_count(a, 0)? != super::kit::cell_count(a, 1)? {
        return fail(WorksheetErrorCode::NA);
    }
    let left = numbers(super::kit::held_cells(site, a, 0, services)?).map_err(super::kit::paired_cell_error)?;
    let right = numbers(super::kit::held_cells(site, a, 1, services)?).map_err(super::kit::paired_cell_error)?;
    if left.is_empty() || right.is_empty() {
        return fail(WorksheetErrorCode::Div0);
    }
    // The places where both hold a number, in order.
    let mut right = right.iter().peekable();
    let mut sum = 0.0;
    for (at, x) in &left {
        while right.next_if(|(place, _)| place < at).is_some() {}
        if let Some((_, y)) = right.next_if(|(place, _)| place == at) {
            sum = k::excel_numeric::excel_x87_add(sum, term(*x, *y));
        }
    }
    out_with_subnormal(site, Ok(sum))
}

/// The numbers an argument's cells hold, each with its place (text, a logical or a blank cell
/// holds none); an error cell is the result. A number past the double range is a number, whose
/// term is none, so the sum is #NUM! when it pairs with a number (Excel 16.0.20625, stats r4
/// neon-matrices, B1 = ROUND(2^1023*(2-2^-52),-308) and 1 in B2: `=SUMX2MY2(B1:B2,B5:B6)` over
/// "x", 2 is -3, `=SUMX2MY2(B3:B4,B7:B8)` with B1's number and #DIV/0! in B3:B4 #DIV/0!). An
/// array or a reference an array holds as an element is #NUM!, in either argument (sweep280 stats
/// r11 s06 and s06b, G = GROUPBY({"a";"b"},{1;2},LAMBDA(x,x),0,0): `=SUMX2PY2({1,2;3,4},G)`,
/// `=SUMXMY2(G,{#N/A,2;3,4})` and `=SUMX2PY2({1;2;4},OFFSET(C1,{0;1;2},0))` are #NUM!,
/// `=SUMXMY2({1,2;3,#N/A},G)` #N/A).
fn numbers(held: super::kit::HeldCells) -> Step<Vec<(u64, f64)>> {
    let mut found = Vec::new();
    for (at, cell) in held.cells {
        match cell.core_ref() {
            CoreRef::Number(n) => found.push((at, n)),
            CoreRef::Error(code) => return fail(code),
            CoreRef::Array(_) | CoreRef::Reference(_) => return fail(WorksheetErrorCode::Num),
            _ => {}
        }
    }
    Ok(found)
}

/// An argument as a matrix of numbers: every cell must hold a number, read row by row; the first
/// that does not ends the reading (CellReading::InTurn) and is the result, an error as itself and
/// anything else, a blank cell too, #VALUE!. A number past the double range is a number, which
/// the kernel's arithmetic makes #NUM! (`=MMULT(TRANSPOSE(B1:B2),{0;1})` over it and 1 is #NUM!,
/// `=MINVERSE(J1:K2)` over {it,1;0,1} #NUM!). A range costs only the cells it holds, so a whole
/// column is #VALUE! at its first blank (Excel 16.0.20625, stats r4 wide.txt: `=MDETERM(AE:AU)`,
/// `=MINVERSE(AE:AU)` and `=MMULT(AE:AU,AV:AV)` over three numbers are #VALUE!).
fn matrix(
    site: &Site<'_>,
    a: &[CalcValue],
    index: usize,
    services: &mut crate::call::EvalServices<'_>,
) -> Step<Vec<Vec<f64>>> {
    let held = super::kit::held_until(site, a, index, services, &mut |cell| !matches!(cell.core_ref(), CoreRef::Number(_)))?;
    let mut values = Vec::new();
    for (at, cell) in held.cells {
        // A place before this cell that holds none is blank.
        if at != values.len() as u64 {
            return fail(WorksheetErrorCode::Value);
        }
        match cell.core_ref() {
            CoreRef::Number(n) => values.push(n),
            CoreRef::Error(code) => return fail(code),
            _ => return fail(WorksheetErrorCode::Value),
        }
    }
    if values.len() as u64 != held.count {
        return fail(WorksheetErrorCode::Value);
    }
    Ok(values.chunks(held.cols as usize).map(<[f64]>::to_vec).collect())
}
