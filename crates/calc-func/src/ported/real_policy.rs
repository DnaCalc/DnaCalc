use crate::ported::excel_numeric::crt_exp;
use crate::value::WorksheetErrorCode;

/// ln(MAX) rounded down to tenths for the engineering functions. Adjacent doubles
/// bracket this boundary for BESSELI and IMEXP. Worksheet EXP has its own range.
pub(crate) const ENGINEERING_EXP_LIMIT: f64 = 709.7;

pub(crate) fn excel_underflow_to_zero(value: f64) -> f64 {
    if value.is_finite() && value != 0.0 && value.abs() < f64::MIN_POSITIVE {
        0.0
    } else {
        value
    }
}

/// A product as Excel's kernels store it: the x87 product rounded to binary64, a result below the
/// normal range stored as +0, exact or not, while sums and differences keep such a result
/// (`NUM.SUBNORMAL.PRODUCT-ORDER` and `NUM.SUBNORMAL.ADD-SUM` for the operators; the bond prices
/// and yields, sweep280, Excel 16.0.20625: PRICE(DATE(2024,7,2),DATE(2025,1,1),2.5E-308,0,3E-308,
/// 2,0) is 1.28E-306, its accrued 6.9E-309 stored as +0, YIELD(DATE(2024,7,1),DATE(2025,1,1),
/// 2^-1022,2E-306,2E-306,2,0) is 0, its coupon 2^-1022/2 stored as +0, but PRICE(DATE(2024,7,1),
/// DATE(2025,1,1),5E-308,2,3E-308,1,0) is 1.5000000000000023E-308, a difference).
pub(crate) fn excel_stored_mul(a: f64, b: f64) -> f64 {
    excel_underflow_to_zero(crate::ported::excel_numeric::excel_x87_mul(a, b))
}

/// A quotient as Excel's kernels store it ([`excel_stored_mul`]).
pub(crate) fn excel_stored_div(a: f64, b: f64) -> f64 {
    excel_underflow_to_zero(crate::ported::excel_numeric::excel_x87_div(a, b))
}

/// One stored step of the security formulas that go on past an overflow: an x87 result stored to
/// binary64, where an overflow, a subnormal or a step with no value (0/0) reads back as 0 and the
/// formula continues with it (ODDLPRICE, ODDLYIELD: Excel 16.0.20625 through Touchstone, lane fxc1
/// 2026-12-11; YIELDMAT: sweep280, where YIELDMAT(45000,45001,44000,0,1E-305,0), whose quotient
/// times the year ratio overflows, and YIELDMAT(45000,45365,44000,0,1E-306,0), whose price over 100
/// is subnormal, are 0; YIELD's one-coupon quotient, where 0/0 is 0 too).
pub(crate) fn excel_stored_or_zero(value: f64) -> f64 {
    if value.is_normal() { value } else { 0.0 }
}

/// The last addition of a running sum of PRICE, DURATION and ODDFPRICE: one that passes the largest
/// double reads back as 0, while a sum already past it stays so and the function is #NUM!. With five
/// payments and a yield of 0, PRICE(DATE(2024,2,29),DATE(2026,8,31),r,0,100,2,0) is 1.7976931348623155e308
/// at a rate whose 250-fold is just below the range and 100, the redemption, one step higher; at 1E+306 and a
/// yield of 0.06 the fourth of the five sums overflows and it is #NUM! (Excel 16.0.20729, engine cases ms-cpdays-*).
pub(crate) fn excel_last_sum(sum: f64, last: f64) -> f64 {
    let total = crate::ported::excel_numeric::excel_x87_add(sum, last);
    if sum.is_finite() && last.is_finite() && !total.is_finite() { 0.0 } else { total }
}

/// Excel's negation: a number whose high 16 bits are zero (+0 and the positives below 2^-1026,
/// crate::catalogue::excel_hi16_zero) is left as it is, every other one changes sign, so a value
/// below 2^-1026 of either sign comes out positive (NUM.SUBNORMAL.NEGATE). FV and PV negate their
/// balance with it, RATE its next rate (Excel 16.0.20625.20142, dc-j9k.97), WEIBULL its power.
pub(crate) fn excel_negate(value: f64) -> f64 {
    if crate::catalogue::excel_hi16_zero(value) { value } else { -value }
}

/// A sum or difference as those formulas store it ([`excel_stored_or_zero`]): past the double range
/// or with no value it reads back as 0, but a result below the normal range is kept, as the
/// operators keep it (`NUM.SUBNORMAL.ADD-SUM`; sweep280 money r16 N09, Excel 16.0.20625:
/// ODDLYIELD(DATE(2024,7,1),DATE(2025,1,1),DATE(2024,1,1),0,2.5E-308,2.6E-308,2,0) is
/// 0.08000000000000015 from the difference 1E-309 of redemption and price, and
/// ODDLPRICE(DATE(2024,1,2),DATE(2024,1,3),DATE(2024,1,1),1E-307,680,2.5E-308,1,0) is the
/// difference 1.06837606837606E-310).
pub(crate) fn excel_stored_sum_or_zero(value: f64) -> f64 {
    if value.is_finite() { value } else { 0.0 }
}

/// The value Excel's number past the largest double ([`crate::value::CalcValue::is_excel_overflow`], a NaN's
/// bits) stands for where a reader hands it on to the kernel ([`crate::catalogue`]'s `num_as_stored`):
/// past every finite number, with its sign, here the infinity of that sign. The kernel's own limits and
/// stored steps then give Excel's answer (Excel 16.0.20625, sweep280 money r5 OVR, E1 =
/// ROUND(8E+307*2,-308) and E2 its negative): ERF(E1) is 1 and ERF(E2) -1, ERFC(E1) 0, GESTEP(E1,1) 1 and
/// DELTA(E1,1) 0, IMEXP(E2) "0"; a stored product past the range reads 0, so TBILLPRICE(45000,45100,E1)
/// is 100 and PRICEMAT(45000,45365,44900,0.05,E1,0) prices without its discount, while
/// TBILLPRICE(45000,45100,E2) is #NUM! for its sign. NPV's rate, MIRR's reinvestment rate and MOD's
/// divisor take it as a number with no value instead, and every other reader stops at it with #NUM!.
pub(crate) fn beyond_every_number(n: f64) -> f64 {
    if n.is_nan() { f64::INFINITY.copysign(n) } else { n }
}

/// The sign of `n` as comparisons with zero give it: 1 above, -1 below, 0 otherwise, which is 0 for
/// a NaN, which no comparison holds for (Excel 16.0.20625, sweep280 whole r4 hyp1, E1 =
/// ROUND(8E+307*2,-308) and E2 its negative: COTH(E1) and COTH(E2) are 0, SIGN(COTH(E2)) 0,
/// while COTH(-2^1023*(2-2^-52)) is -1).
pub(crate) fn compared_sign(n: f64) -> f64 {
    if n > 0.0 {
        1.0
    } else if n < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// Argument-domain pre-check applied before a real kernel runs. Named after the Excel
/// behaviour it encodes rather than carrying a free numeric limit, so the policy stays a
/// fully comparable (`Eq`) value and the magic threshold lives in one place (`check_arg`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArgDomainGuard {
    /// No pre-check; every finite argument reaches the kernel.
    None,
    /// Excel circular trig (`SIN/COS/TAN/COT/SEC/CSC`): reject `|x| >= 2^27` with `#NUM!`.
    CircularTrigOverflow,
}

/// What Excel publishes when a real kernel's raw result is non-finite (`±Inf` / `NaN`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NonFinite {
    /// Pass the raw value through — the kernel cannot produce a non-finite result for
    /// any valid argument (so this never fires; it documents that intent).
    Allow,
    /// Overflow / `NaN` → `#NUM!` (EXP, SINH, COSH, FACT, FACTDOUBLE, DEGREES, PERMUTATIONA).
    Num,
    /// Overflow → saturate to the sign of `arg`, ±1, taken by comparing it with zero (COTH, TANH),
    /// so that an argument with no value (Excel's number past the largest double, handed on as its
    /// NaN, which only COTH's reader does) is neither above nor below zero and saturates to 0.
    SaturateSign,
}

/// Declarative Excel publication rule for a real-valued numeric kernel: how Excel maps
/// the kernel's raw IEEE-754 output — plus an optional argument-domain pre-check — to a
/// published worksheet value.
///
/// Declared once per function and applied at every dispatch site (scalar, array-lift,
/// by-index), so the Excel behaviour is explicit and cannot diverge between paths. This
/// is the declarative companion to the `FunctionMeta` profile enums, and is carried as the
/// `FunctionMeta::real_result_policy` field (re-exported from `crate::function`) so every
/// dispatch path reads the same declared rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExcelRealPolicy {
    /// Argument-domain pre-check applied before the kernel runs.
    pub arg_domain_guard: ArgDomainGuard,
    /// How a non-finite raw result is published.
    pub non_finite: NonFinite,
}

/// Excel's circular trig argument-reduction limit: `SIN/COS/TAN/COT/SEC/CSC` return
/// `#NUM!` once `|x| >= 2^27`. Verified live Excel 16.0 build 20026.
pub(crate) const EXCEL_TRIG_MAX_ABS_ARG: f64 = 134_217_728.0; // 2^27

impl ExcelRealPolicy {
    /// No argument guard, raw passes through unchanged.
    pub const PASS: Self = Self {
        arg_domain_guard: ArgDomainGuard::None,
        non_finite: NonFinite::Allow,
    };
    /// No argument guard; overflow/`NaN` → `#NUM!`.
    pub const FINITE: Self = Self {
        arg_domain_guard: ArgDomainGuard::None,
        non_finite: NonFinite::Num,
    };
    /// No argument guard; overflow → saturate to `±1` (COTH).
    pub const SATURATE_SIGN: Self = Self {
        arg_domain_guard: ArgDomainGuard::None,
        non_finite: NonFinite::SaturateSign,
    };
    /// Circular trig: `|x| >= 2^27` → `#NUM!`; any non-finite result → `#NUM!`.
    pub const CIRCULAR_TRIG: Self = Self {
        arg_domain_guard: ArgDomainGuard::CircularTrigOverflow,
        non_finite: NonFinite::Num,
    };

    /// Argument-domain pre-check only — for `Result`-returning kernels (COT/SEC/CSC) that
    /// own their compute path and just need the `|arg|` guard.
    pub fn check_arg(self, arg: f64) -> Result<(), WorksheetErrorCode> {
        match self.arg_domain_guard {
            ArgDomainGuard::None => Ok(()),
            // A number is inside only when it is below the limit; no NaN is.
            ArgDomainGuard::CircularTrigOverflow if !(arg.abs() < EXCEL_TRIG_MAX_ABS_ARG) => {
                Err(WorksheetErrorCode::Num)
            }
            ArgDomainGuard::CircularTrigOverflow => Ok(()),
        }
    }

    /// Publish a raw `f64` kernel result given its argument.
    pub fn publish(self, arg: f64, raw: f64) -> Result<f64, WorksheetErrorCode> {
        self.check_arg(arg)?;
        if raw.is_finite() {
            return Ok(raw);
        }
        match self.non_finite {
            NonFinite::Allow => Ok(raw),
            NonFinite::Num => Err(WorksheetErrorCode::Num),
            NonFinite::SaturateSign => Ok(compared_sign(arg)),
        }
    }

    /// Wrap a raw `f64 -> f64` kernel into the guarded `Fn(f64) -> Result<f64, _>` the
    /// unary surface helpers consume — so the policy applies to scalars and array
    /// elements alike, at every dispatch site.
    pub fn wrap(
        self,
        raw_kernel: impl Fn(f64) -> f64 + Copy,
    ) -> impl Fn(f64) -> Result<f64, WorksheetErrorCode> + Copy {
        move |n| self.check_arg(n).and_then(|()| self.publish(n, raw_kernel(n)))
    }
}

/// The order of two numbers a reader handed on: by value, and a number past the double range
/// (stored as the NaN of its exponent carry) past every number on its sign's side, two of them by
/// their bits: IEEE 754's total order, as comparison::overflow_numbers states for the operators.
/// Excel 16.0.20625 (sweep280 stats overflow, B1 = ROUND(8E+307*2,-308)): `=SORT(VSTACK(B1,1,2))`
/// is {1;2;B1}, `=MEDIAN(VSTACK(B1,1,2))` 2, `=FREQUENCY({1;2;4},VSTACK(B1,1,2))` {1;1;1;0}.
pub(crate) fn value_order(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or_else(|| a.total_cmp(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn excel_real_policy_finite_maps_overflow_to_num() {
        let p = ExcelRealPolicy::FINITE;
        assert_eq!(
            p.publish(1000.0, crt_exp(1000.0_f64)),
            Err(WorksheetErrorCode::Num)
        );
        assert_eq!(p.publish(1.0, crt_exp(1.0_f64)), Ok(crt_exp(1.0_f64)));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn excel_real_policy_saturate_sign_publishes_unit() {
        let p = ExcelRealPolicy::SATURATE_SIGN;
        // cosh/sinh = Inf/Inf = NaN at large |x|.
        assert_eq!(p.publish(800.0, f64::NAN), Ok(1.0));
        assert_eq!(p.publish(-800.0, f64::NAN), Ok(-1.0));
        assert_eq!(p.publish(1.0, 1.3130352854993312), Ok(1.3130352854993312));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn excel_real_policy_circular_trig_guards_arg_at_two_pow_27() {
        let p = ExcelRealPolicy::CIRCULAR_TRIG;
        assert_eq!(p.publish(134_217_727.0, 0.5), Ok(0.5));
        assert_eq!(p.publish(134_217_728.0, 0.5), Err(WorksheetErrorCode::Num));
        assert_eq!(p.publish(-134_217_728.0, 0.5), Err(WorksheetErrorCode::Num));
        assert_eq!(p.check_arg(134_217_728.0), Err(WorksheetErrorCode::Num));
        assert_eq!(p.check_arg(1.0), Ok(()));
    }

    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn excel_real_policy_wrap_threads_through_kernel() {
        let sin = ExcelRealPolicy::CIRCULAR_TRIG.wrap(f64::sin);
        assert_eq!(sin(0.0), Ok(0.0));
        assert_eq!(sin(200_000_000.0), Err(WorksheetErrorCode::Num));
    }
}
