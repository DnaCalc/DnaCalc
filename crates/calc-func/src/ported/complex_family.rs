//! The complex-number engineering functions' arithmetic, parsing and text rendering, ported from
//! OxFunc functions/complex_family.rs; the argument reading lives in the engineering family.

use crate::ported::excel_numeric::{
    crt_hypot,
    excel_sqrt_staged, excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_recip, excel_x87_sub,
};
use crate::value::WorksheetErrorCode;

const HYPERBOLIC_SINGLE_EXP_MIN: f64 = 20.0;
const HYPERBOLIC_COSH_SERIES_MAX: f64 = 0.0001;

fn flush_subnormal(value: f64) -> f64 {
    if value.is_subnormal() { 0.0 } else { value }
}

/// A product of two parts, stored: below the normal range it is +0 (NUM.SUBNORMAL.PRODUCT-ORDER),
/// while a sum, difference or negation keeps its subnormal, which the text shows as 0 or -0
/// (sweep280, Excel 16.0.20625, N3 = 2^-1023 computed in a cell: IMSIN(-N3), IMSINH(-N3),
/// IMCOSH("1e-200+1e-120i") and IMSQRT("1+3e-308i") have no such part, "0", "0", "1" and "1";
/// IMSUM(-N3,"2i"), IMSUB(0,N3), IMCONJUGATE(-N3) and IMTAN(-N3) keep it, "-0+2i" and "-0").
fn product(a: f64, b: f64) -> f64 {
    flush_subnormal(a * b)
}

/// Whether `x` divides as zero: Excel's division takes a divisor below the normal range for 0, as
/// the `/` operator does (NUM.SUBNORMAL.DIVISOR; sweep280, Excel 16.0.20625, N3 = 2^-1023 computed in
/// a cell: IMDIV(1,N3), IMDIV(N3,N3), IMCOT(N3), IMCSC(N3) and IMPOWER(-N3,1) are #NUM!,
/// IMARGUMENT(N3) and IMARGUMENT(2^-1074) #DIV/0!). IMCSCH, which does not divide, takes 1/N3.
fn zero_divisor(x: f64) -> bool {
    x.abs() < f64::MIN_POSITIVE
}

/// The complex grammar supplies the sign and accepts only an ASCII point here.
/// VALUE handles the 15-digit limit, decimal position and x87 scaling. A direct
/// binary64 conversion can miss by a bit even at 10^-17 (Excel 20625, dc-3uocj).
fn parse_ascii_decimal_15(text: &str) -> Option<f64> {
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, exponent.parse::<i64>().ok()?),
        None => (text, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if (whole.is_empty() && fraction.is_empty())
        || !whole.bytes().chain(fraction.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    if fraction.is_empty() {
        return crate::value_text::decimal(whole, exponent);
    }
    let scale = exponent.checked_sub(fraction.len() as i64)?;
    crate::value_text::decimal(&[whole, fraction].concat(), scale)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ParsedComplex {
    pub(crate) re: f64,
    pub(crate) im: f64,
    pub(crate) suffix: Option<char>,
}
impl ParsedComplex {
    pub(crate) const fn new(re: f64, im: f64, suffix: Option<char>) -> Self {
        Self { re, im, suffix }
    }
    /// Each product is the x87 one stored to binary64, and each part their stored x87 sum or
    /// difference (dc-c2jb9, lane cbn1: the sweep's real IMPRODUCT row of seven factors is
    /// 7.1767166915624E+28 that way, 7.17671669156239E+28 with binary64 products; 1,500 of
    /// 1,500 fresh complex products of two to seven factors match, where keeping both products
    /// in the registers before one store matched 1,428).
    pub(crate) fn mul(self, other: Self) -> Self {
        // A product below the normal range is 0 before the sum, as in IMDIV (sweep280, Excel 16.0.20625:
        // IMPRODUCT("1.2e-154+1.2e-154i","1.2e-154-1.2e-154i") is "0", ("2e-154+1e-154i")("2e-154-1e-154i")
        // "4E-308").
        let product = |a: f64, b: f64| flush_subnormal(excel_x87_mul(a, b));
        Self::new(
            excel_x87_sub(product(self.re, other.re), product(self.im, other.im)),
            excel_x87_add(product(self.re, other.im), product(self.im, other.re)),
            None,
        )
    }
    pub(crate) fn div(self, other: Self) -> Result<Self, WorksheetErrorCode> {
        if zero_divisor(other.re) && zero_divisor(other.im) {
            return Err(WorksheetErrorCode::Num);
        }
        // Scale by the larger denominator component before forming the quotient. The
        // algebraically equivalent squared-denominator expression loses tiny/huge inputs
        // and has different rounding on ordinary inputs. W111's independent real and
        // complex-text captures distinguish these operation graphs, including the small
        // imaginary residual in (3e150+4e150i)/(3e150+4e150i).
        // Excel 16.0.20625 (dc-j9k.682): the final quotients are x87 extended divisions stored to binary64
        // (84.00048828125 / -1048575.9999847412 is one unit below the binary64 quotient).
        // Excel flushes the ratio and products before the additions. The final divisions
        // still consume a subnormal numerator produced by cancellation (dc-j9k.837).
        let product = |value, ratio| flush_subnormal(value * ratio);
        let (re, im) = if other.re.abs() >= other.im.abs() {
            let ratio = flush_subnormal(other.im / other.re);
            let denominator = other.re + product(other.im, ratio);
            (
                excel_x87_div(self.re + product(self.im, ratio), denominator),
                excel_x87_div(self.im - product(self.re, ratio), denominator),
            )
        } else {
            let ratio = flush_subnormal(other.re / other.im);
            let denominator = other.im + product(other.re, ratio);
            (
                excel_x87_div(product(self.re, ratio) + self.im, denominator),
                excel_x87_div(product(self.im, ratio) - self.re, denominator),
            )
        };
        Ok(Self::quotient(re, im))
    }
    fn quotient(re: f64, im: f64) -> Self {
        // Arithmetic underflow is a zero component before text assembly. This differs
        // from formatting a nonzero normal input whose 15-digit decimal falls below MIN.
        Self::new(flush_subnormal(re), flush_subnormal(im), None)
    }
    /// Both parts times `factor`, each an x87 product stored to binary64 and a result below the normal
    /// range 0: the logarithm of another base from the natural one.
    pub(crate) fn scaled(self, factor: f64) -> Self {
        Self::quotient(excel_x87_mul(self.re, factor), excel_x87_mul(self.im, factor))
    }
    pub(crate) fn conj(self) -> Self {
        Self::new(self.re, -self.im, None)
    }
    pub(crate) fn abs(self) -> f64 {
        crt_hypot(self.re, self.im)
    }
    /// IMABS scales by the larger magnitude: `large * sqrt(1 + (small / large)^2)`, each of the five
    /// operations an x87 one stored to binary64 (dc-j9k.522; sweep280, Excel 16.0.20625: 215 of 215
    /// integer operands chosen where the orders of rounding disagree, where binary64 arithmetic with an
    /// x87 root matched 116 and the code this replaced, 60). The double rounding of the root is what
    /// looked like a series `1 + (y - 1) / 2` below (y - 1)^2 = 2^-61 (dc-fwm0u). A zero part leaves
    /// the other's magnitude, Excel's overflow number included (sweep280, Excel 16.0.20625, G2 =
    /// ROUND(2^1023*(2-2^-52),-307): IMABS(G2) is G2 itself, as IMREAL(G2) is).
    pub(crate) fn worksheet_abs(self) -> f64 {
        let re = self.re.abs();
        let im = self.im.abs();
        if im == 0.0 || re == 0.0 {
            return if im == 0.0 { re } else { im };
        }
        let large = re.max(im);
        let ratio = excel_x87_div(re.min(im), large);
        let root = excel_sqrt_staged(excel_x87_add(1.0, excel_x87_mul(ratio, ratio)));
        excel_x87_mul(large, root)
    }
    /// IMARGUMENT: the arctangent of the parts' ratio with the quadrant offset; a real part that
    /// divides as zero puts the angle on the imaginary axis, and with no imaginary part it is #DIV/0!,
    /// as is a ratio that is no finite number (sweep280, Excel 16.0.20625: IMARGUMENT("1e-300+1e10i") and,
    /// for Excel's overflow number G2, IMARGUMENT(G2) are #DIV/0!).
    pub(crate) fn argument(self) -> Result<f64, WorksheetErrorCode> {
        let re = normalize_zero(self.re);
        let im = normalize_zero(self.im);
        if zero_divisor(re) {
            return if im == 0.0 {
                Err(WorksheetErrorCode::Div0)
            } else {
                Ok(im.signum() * std::f64::consts::FRAC_PI_2)
            };
        }
        let ratio = excel_x87_div(im, re);
        if !ratio.is_finite() {
            return Err(WorksheetErrorCode::Div0);
        }
        let result = if re < 0.0 {
            crate::ported::excel_numeric::excel_atan_plus(ratio, std::f64::consts::PI.copysign(im))
        } else {
            crate::ported::excel_numeric::excel_atan_reduced(ratio)
        };
        Ok(if result.abs() < f64::MIN_POSITIVE {
            0.0
        } else {
            result
        })
    }
    pub(crate) fn exp(self) -> Self {
        // Excel saturates the real exponential at the largest double (IMEXP("710+i") is
        // 9.71297746009434E+307+1.51270661257499E+308i, dc-j9k.357) and flushes a subnormal
        // exp(re) to 0 before multiplying by circular factors (IMEXP("-709+1e9i") = "0", dc-shqi1).
        let flush = flush_subnormal;
        let s = if self.re > super::real_policy::ENGINEERING_EXP_LIMIT {
            f64::MAX
        } else {
            flush(crate::ported::excel_numeric::excel_exp(self.re))
        };
        // Past 2^27 - 1, the bound IMSIN, IMCOS and IMPOWER have, both circular factors are the largest
        // double, whatever the sign (dc-j9k.357 sweep; sweep280, Excel 16.0.20625: "-1+134217727.5i" is
        // 6.61334345850887E+307 in both parts, e^-1 DBL_MAX, while "-1+134217727i" computes).
        let (sin, cos) = if self.im.abs() > 134_217_727.0 {
            (f64::MAX, f64::MAX)
        } else {
            (
                crate::ported::excel_numeric::excel_sin(self.im),
                crate::ported::excel_numeric::excel_cos(self.im),
            )
        };
        Self::new(flush(crate::ported::excel_numeric::excel_x87_mul(s, cos)), flush(crate::ported::excel_numeric::excel_x87_mul(s, sin)), None)
    }
    pub(crate) fn ln(self) -> Result<Self, WorksheetErrorCode> {
        // Excel (dc-j9k.175, live probes): the squares flush subnormal results; a sum that is 0 or
        // infinite is #NUM!, and so is an overflowing im/re ratio (1e-300-1.8e8i). Only when both parts are
        // nonzero: a real or pure imaginary argument takes the real route (IMLN("1e-300") = -690.78).
        let square = |x: f64| {
            let value = x * x;
            if value < f64::MIN_POSITIVE { 0.0 } else { value }
        };
        let sum = square(self.re) + square(self.im);
        if self.re != 0.0 && self.im != 0.0 && (sum == 0.0 || !sum.is_finite()) {
            return Err(WorksheetErrorCode::Num);
        }
        // A square below the normal range is dropped from the modulus too, so a part that small
        // stops counting (dc-krfr5, Excel 16.0.20625.20142: IMLN("-3.4085115977066143E-152
        // +1.8264422038020692E-157i") has real part ln 3.4085115977066143E-152).
        let dropped = |part: f64| part != 0.0 && square(part) == 0.0;
        let off_axis = self.re != 0.0 && self.im != 0.0;
        let mag = if off_axis && (dropped(self.re) || dropped(self.im)) { sum.sqrt() } else { self.abs() };
        if mag == 0.0 {
            return Err(WorksheetErrorCode::Num);
        }
        // Off the real axis the argument is IMARGUMENT's (atan of the part ratio with the quadrant
        // offset), not atan2 (dc-krfr5: 800 of 800 random operands; atan2 differed at the 15th
        // digit); where it is #DIV/0!, an overflowing ratio, the logarithm is #NUM!. On the real axis
        // the angle is 0 or pi with no division (sweep280, Excel 16.0.20625: IMLN(N3) and IMLN(-N3)
        // compute for N3 = 2^-1023, where IMARGUMENT(N3) is #DIV/0!).
        let im = if self.im == 0.0 {
            if self.re < 0.0 { std::f64::consts::PI } else { 0.0 }
        } else {
            self.argument().map_err(|_| WorksheetErrorCode::Num)?
        };
        Ok(Self::new(crate::ported::excel_numeric::excel_log(mag), flush_subnormal(im), None))
    }
    pub(crate) fn sqrt(self) -> Self {
        // IMSQRT has a distinct magnitude graph from IMABS: square each component with
        // subnormal arithmetic results flushed, add, then take two square roots. The
        // retained W111 term/sum controls also distinguish finite-term sum overflow
        // (published zero) from an overflowing individual square (published #NUM!).
        let square = |x: f64| {
            let value = x * x;
            if value < f64::MIN_POSITIVE {
                0.0
            } else {
                value
            }
        };
        let re_square = square(self.re);
        let im_square = square(self.im);
        let sum = re_square + im_square;
        if re_square.is_finite() && im_square.is_finite() && sum.is_infinite() {
            return Self::new(0.0, 0.0, None);
        }
        let radius = crate::ported::excel_numeric::excel_sqrt_staged(crate::ported::excel_numeric::excel_sqrt_staged(sum));
        // IMSQRT publishes angle zero for the argument primitive's zero/ratio errors;
        // IMARGUMENT exposes #DIV/0! for those same input boundaries.
        let argument = self.argument().unwrap_or(0.0);
        let angle = argument / 2.0;
        Self::new(
            product(radius, crate::ported::excel_numeric::excel_cos(angle)),
            product(radius, crate::ported::excel_numeric::excel_sin(angle)),
            None,
        )
    }
    /// `(cosh y, sinh y)` as IMSIN and IMCOS form them, `(e + 1/e) / 2` and `(e - 1/e) / 2` from
    /// `e = EXP(y)`. That exponential has IMEXP's range: above 709.7, or with e below the normal range
    /// (so that 1/e overflows), the function is #NUM! (sweep280, Excel 16.0.20625: "0.5+709.7i" computes
    /// and "0.5+709.70000000001i" is #NUM!; "0.5-708.396418532264i" computes and ...265i, where e^y
    /// falls below 2^-1022, is #NUM!; 0, 0.5 and 1e-10 real parts alike).
    fn circular_hyperbolic_parts(self) -> Result<(f64, f64), WorksheetErrorCode> {
        let positive = crate::ported::exp_fn::exp_kernel(self.im);
        if self.im > super::real_policy::ENGINEERING_EXP_LIMIT || positive < f64::MIN_POSITIVE {
            return Err(WorksheetErrorCode::Num);
        }
        let negative = crate::ported::excel_numeric::excel_x87_recip(positive);
        Ok(((positive + negative) / 2.0, (positive - negative) / 2.0))
    }
    pub(crate) fn sin(self) -> Result<Self, WorksheetErrorCode> {
        let (sin, cos) = complex_circular_parts(self.re);
        let (cosh, sinh) = self.circular_hyperbolic_parts()?;
        Ok(Self::new(product(sin, cosh), product(cos, sinh), None))
    }
    pub(crate) fn cos(self) -> Result<Self, WorksheetErrorCode> {
        let (sin, cos) = complex_circular_parts(self.re);
        let (cosh, sinh) = self.circular_hyperbolic_parts()?;
        Ok(Self::new(product(cos, cosh), product(-sin, sinh), None))
    }
    /// Excel 20527 takes the imaginary limit before reducing the real argument.
    /// Probes on either side of each boundary distinguish the two strict limits.
    fn tangent_imaginary_limit(self) -> Option<f64> {
        (self.im > 354.5 || self.im < -354.0).then(|| self.im.signum())
    }

    pub(crate) fn tan(self) -> Result<Self, WorksheetErrorCode> {
        if let Some(im) = self.tangent_imaginary_limit() {
            return Ok(Self::new(0.0, im, None));
        }
        crate::ported::real_policy::ExcelRealPolicy::CIRCULAR_TRIG.check_arg(self.re)?;
        if self.im == 0.0 {
            return Ok(Self::new(
                crate::ported::excel_numeric::excel_tan(self.re),
                0.0,
                None,
            ));
        }
        let (sin, cos) = complex_circular_parts(self.re);
        let (cosh_double, sinh_double) = double_angle_hyperbolic(2.0 * self.im);
        // Store the hyperbolic sum before the circular subtraction, as in cotangent.
        let denom = excel_x87_sub(cosh_double + 1.0, 2.0 * sin * sin);
        if denom == 0.0 {
            return Err(WorksheetErrorCode::Num);
        }
        // Off-axis Excel 20527 controls retain the scalar SIN/COS reduction in
        // the double-angle numerator (eng19; jnt_parity_complex D389).
        let re = excel_x87_div(2.0 * sin * cos, denom);
        Ok(Self::new(
            if re.is_subnormal() { 0.0 } else { re },
            excel_x87_div(sinh_double, denom),
            None,
        ))
    }
    /// The direct real-axis IMSINH/IMCOSH results have EXP's overflow domain.
    /// Their reciprocal companions retain the wider runtime computation.
    pub(crate) fn check_real_hyperbolic_domain(self) -> Result<(), WorksheetErrorCode> {
        if self.im == 0.0 && !crate::ported::exp_fn::exp_kernel(self.re.abs()).is_finite() {
            return Err(WorksheetErrorCode::Num);
        }
        Ok(())
    }
    /// Excel 20527 complex hyperbolic parts `(sinh(x), cosh(x))` (dc-ymjf.2.139):
    /// - `|x| >= 20.0`: `EXP(|x|) / 2.0`, infinite where `EXP(|x|)`
    ///   overflows (real-axis `IMSINH`/`IMCOSH` enforce `EXP`'s domain via
    ///   `check_real_hyperbolic_domain`).
    /// - `|x| < 20.0`: `em = EXP(-x)`, `inv = 1.0 / em`, `sinh = (inv - em) / 2.0` (or
    ///   `x + x^3/6 + x^5/120` for `|x| <= 0.01`), `cosh = (inv + em) / 2.0` (or
    ///   `1.0 + x^2/2` for `|x| <= 0.0001`).
    fn hyperbolic_parts(x: f64) -> (f64, f64) {
        // Past EXP's range both parts are infinite, and so beyond every limit is Excel's overflow
        // number (sweep280, Excel 16.0.20625: IMSECH(710), IMCSCH(1E+300) and IMSECH(G2) are "0").
        if !(x.abs() < HYPERBOLIC_SINGLE_EXP_MIN) {
            let half = crate::ported::exp_fn::exp_kernel(x.abs()) / 2.0;
            let half = if half.is_finite() { half } else { f64::INFINITY };
            return (if x < 0.0 { -half } else { half }, half);
        }
        let em = crate::ported::exp_fn::exp_kernel(-x);
        let inv = excel_x87_recip(em);
        let sinh = if x.abs() <= 0.01 {
            sinh_series(x)
        } else {
            excel_x87_sub(inv, em) / 2.0
        };
        let cosh = if x.abs() <= HYPERBOLIC_COSH_SERIES_MAX {
            excel_x87_add(1.0, (x * x) / 2.0)
        } else {
            excel_x87_add(inv, em) / 2.0
        };
        (sinh, cosh)
    }
    /// Off-axis overflow-avoidance branch for `x > 709.0 || x < -708.0` (matching the
    /// `2y > 709.0 || 2y < -708.0` threshold of `IMTAN`/`IMCOT`): Excel computes
    /// `EXP(|x| + LN(cos(y)/2))` and `EXP(|x| + LN(sin(y)/2))` without `abs()`, so
    /// non-positive `cos(y)` or `sin(y)` produces `NaN` (`#NUM!`).
    fn large_off_axis_hyperbolic(self) -> Option<(f64, f64)> {
        if self.exceeds_off_axis_hyperbolic_limit() {
            let (sin_im, cos_im) = complex_circular_parts(self.im);
            let ax = self.re.abs();
            let log_pos = |t: f64| {
                if t > 0.0 {
                    crate::ported::excel_numeric::excel_log(t)
                } else {
                    f64::NAN
                }
            };
            let re_mag = crate::ported::exp_fn::exp_kernel(ax + log_pos(cos_im / 2.0));
            let im_mag = crate::ported::exp_fn::exp_kernel(ax + log_pos(sin_im / 2.0));
            return Some((re_mag, im_mag));
        }
        None
    }
    fn exceeds_off_axis_hyperbolic_limit(self) -> bool {
        self.im != 0.0 && (self.re > 709.0 || self.re < -708.0)
    }
    pub(crate) fn sinh(self) -> Self {
        if let Some((re_mag, im_mag)) = self.large_off_axis_hyperbolic() {
            return Self::new(if self.re < 0.0 { -re_mag } else { re_mag }, im_mag, None);
        }
        let (sinh_re, cosh_re) = Self::hyperbolic_parts(self.re);
        // Preserve the finite real axis when the real primitive overflows: its imaginary component
        // is zero, without forming infinity * sin(0); its real one is still the product with cos 0.
        if self.im == 0.0 && self.re.is_finite() {
            return Self::new(product(sinh_re, 1.0), 0.0, None);
        }
        let (sin_im, cos_im) = complex_circular_parts(self.im);
        Self::new(product(sinh_re, cos_im), product(cosh_re, sin_im), None)
    }
    pub(crate) fn cosh(self) -> Self {
        if let Some((re_mag, im_mag)) = self.large_off_axis_hyperbolic() {
            return Self::new(re_mag, if self.re < 0.0 { -im_mag } else { im_mag }, None);
        }
        let (sinh_re, cosh_re) = Self::hyperbolic_parts(self.re);
        if self.im == 0.0 && self.re.is_finite() {
            return Self::new(cosh_re, 0.0, None);
        }
        let (sin_im, cos_im) = complex_circular_parts(self.im);
        Self::new(product(cosh_re, cos_im), product(sinh_re, sin_im), None)
    }
    pub(crate) fn cot(self) -> Result<Self, WorksheetErrorCode> {
        if let Some(im) = self.tangent_imaginary_limit() {
            return Ok(Self::new(0.0, -im, None));
        }
        if self.im == 0.0 {
            // The real-axis cotangent uses the scalar tangent and one reciprocal.
            // Outside the scalar domain IMCOT publishes zero, while IMTAN is #NUM!; Excel's overflow
            // number is outside it too (sweep280, Excel 16.0.20625: IMCOT(2^27) and IMCOT(G2) are "0").
            if crate::ported::real_policy::ExcelRealPolicy::CIRCULAR_TRIG.check_arg(self.re).is_err() {
                return Ok(Self::new(0.0, 0.0, None));
            }
            let tangent = crate::ported::excel_numeric::excel_tan(self.re);
            if zero_divisor(tangent) {
                return Err(WorksheetErrorCode::Num);
            }
            return Ok(Self::new(
                crate::ported::excel_numeric::excel_x87_recip(tangent),
                0.0,
                None,
            ));
        }
        crate::ported::real_policy::ExcelRealPolicy::CIRCULAR_TRIG.check_arg(self.re)?;
        let (sin, cos) = complex_circular_parts(self.re);
        let (cosh_double, sinh_double) = double_angle_hyperbolic(2.0 * self.im);
        // Store the sum first, then subtract the circular term in x87 precision.
        // At im = 19 the subtraction can land on a binary64 midpoint.
        let denom = excel_x87_sub(cosh_double + 1.0, 2.0 * cos * cos);
        if denom == 0.0 {
            return Err(WorksheetErrorCode::Num);
        }
        let re = excel_x87_div(2.0 * sin * cos, denom);
        Ok(Self::new(
            if re.is_subnormal() { 0.0 } else { re },
            excel_x87_div(-sinh_double, denom),
            None,
        ))
    }
    pub(crate) fn sec(self) -> Result<Self, WorksheetErrorCode> {
        if self.im == 0.0 {
            let real = crate::ported::sec::sec_kernel(self.re)?;
            return Ok(Self::new(real, 0.0, None));
        }
        // IMCSC's form with cos for sin (dc-f566q, Excel 16.0.20625 through Touchstone, lane cbn1:
        // 1,501 of 1,507 random operands, where 1/cos(z) held 737; the six left are IMCSC's too).
        let magnitude = self.im.abs();
        if magnitude > 354.0 {
            return self.circular_reciprocal(false);
        }
        crate::ported::real_policy::ExcelRealPolicy::CIRCULAR_TRIG.check_arg(self.re)?;
        let (sin, cos) = complex_circular_parts(self.re);
        let (sinh, cosh, cosh_double) = self.reciprocal_hyperbolic_parts();
        let denom = Self::reciprocal_denominator(cosh_double, cos);
        if denom == 0.0 {
            return Err(WorksheetErrorCode::Num);
        }
        Ok(Self::quotient(
            excel_x87_mul(cos, excel_x87_div(cosh, denom)),
            excel_x87_mul(sin, excel_x87_div(sinh, denom)),
        ))
    }
    /// `(sinh y, cosh y, cosh 2y)` as IMCSC and IMSEC form them (dc-j9k.604): the series and
    /// single-exponential forms apply separately to y and 2y.
    fn reciprocal_hyperbolic_parts(self) -> (f64, f64, f64) {
        let magnitude = self.im.abs();
        let hyperbolic = Self::hyperbolic_parts(self.im);
        let (sinh, cosh) = if magnitude <= HYPERBOLIC_COSH_SERIES_MAX || magnitude >= HYPERBOLIC_SINGLE_EXP_MIN {
            hyperbolic
        } else {
            let positive = crate::ported::exp_fn::exp_kernel(self.im);
            let negative = crate::ported::excel_numeric::excel_x87_recip(positive);
            let sinh = if magnitude <= 0.01 {
                hyperbolic.0
            } else {
                (positive - negative) / 2.0
            };
            (sinh, (positive + negative) / 2.0)
        };
        let doubled = 2.0 * self.im;
        let cosh_double = if doubled.abs() <= HYPERBOLIC_COSH_SERIES_MAX {
            1.0 + doubled * doubled / 2.0
        } else if doubled.abs() >= HYPERBOLIC_SINGLE_EXP_MIN {
            Self::hyperbolic_parts(doubled).1
        } else {
            let exponential = crate::ported::exp_fn::exp_kernel(doubled);
            (exponential + 1.0 / exponential) / 2.0
        };
        (sinh, cosh, cosh_double)
    }
    pub(crate) fn csc(self) -> Result<Self, WorksheetErrorCode> {
        let magnitude = self.im.abs();
        if self.im == 0.0 {
            // The real axis takes CSC's x87 reciprocal of SIN, as IMSEC takes SEC's (dc-j9k.78; lane
            // cbn1, run 7, lane fzb1's deep-fuzzer rows: IMCSC of 768929.19953..., -4.4544e-12 and
            // 1.3333e-146 publish Excel's 2.10060973582265, -224504994719.109 and
            // 7.50028942138611E+145, the binary64 reciprocal one unit off).
            let real = crate::ported::csc::csc_kernel(self.re).map_err(|error| match error {
                WorksheetErrorCode::Div0 => WorksheetErrorCode::Num,
                other => other,
            })?;
            return Ok(Self::new(real, 0.0, None));
        }
        if magnitude > 354.0 {
            return self.circular_reciprocal(true);
        }
        crate::ported::real_policy::ExcelRealPolicy::CIRCULAR_TRIG.check_arg(self.re)?;
        let (sin, cos) = complex_circular_parts(self.re);
        let (sinh, cosh, cosh_double) = self.reciprocal_hyperbolic_parts();
        // Excel 16.0.20625.20142 (dc-j9k.604) divides the hyperbolic factors by the
        // half-denominator before the circular products. The quotient can overflow
        // before a small circular factor would bring the finished component into range.
        let denom = Self::reciprocal_denominator(cosh_double, sin);
        if denom == 0.0 {
            return Err(WorksheetErrorCode::Num);
        }
        Ok(Self::quotient(
            excel_x87_mul(sin, excel_x87_div(cosh, denom)),
            excel_x87_mul(-cos, excel_x87_div(sinh, denom)),
        ))
    }
    // Both functions store the circular square before adding sinh²(y). Near a binary64
    // midpoint the x87 product rounds twice, visible even for cosh(2y) = 1 (dc-f566q,
    // Touchstone 16.0.20625.20206, IMSEC("3.7554931640625+1E-9i")).
    fn reciprocal_denominator(cosh_double: f64, circular: f64) -> f64 {
        let square = excel_x87_mul(circular, circular);
        excel_x87_sub((cosh_double - 1.0) / 2.0, -square)
    }

    /// IMSEC (`cosecant` false) and IMCSC beyond |y| = 354: cosh y and |sinh y| are both e^|y| / 2
    /// there, and Excel divides the circular parts by it, `(cos x + i sgn(y) sin x) / (e^|y| / 2)`
    /// for the secant and `(sin x - i sgn(y) cos x) / (e^|y| / 2)` for the cosecant, rather than
    /// taking the reciprocal of IMCOS or IMSIN (dc-f566q; lane cbn1, run 7, Excel 16.0.20625 through
    /// Touchstone: 100000+700i, 0.151747768852237+361.773512649352i and
    /// -322451.498407668-496.229529663752i publish Excel's 15 digits in both functions, where the
    /// reciprocal was one unit off in the smaller part).
    fn circular_reciprocal(self, cosecant: bool) -> Result<Self, WorksheetErrorCode> {
        // Excel applies the imaginary limit before evaluating the real angle (dc-j9k.397).
        if self.im > 709.0 || self.im < -708.0 {
            return Ok(Self::new(0.0, 0.0, None));
        }
        let (sin, cos) = complex_circular_parts(self.re);
        let half = crate::ported::exp_fn::exp_kernel(self.im.abs()) / 2.0;
        let sign = self.im.signum();
        let (re, im) = if cosecant { (sin, -sign * cos) } else { (cos, sign * sin) };
        // The two quotients also round through x87 before the binary64 store
        // (dc-f566q, "30+409i" and "3701-409i" distinguish the sine and cosine legs).
        Ok(Self::quotient(excel_x87_div(re, half), excel_x87_div(im, half)))
    }
    pub(crate) fn sech(self) -> Result<Self, WorksheetErrorCode> {
        self.hyperbolic_reciprocal(false)
    }
    pub(crate) fn csch(self) -> Result<Self, WorksheetErrorCode> {
        self.hyperbolic_reciprocal(true)
    }
    fn hyperbolic_reciprocal(self, cosecant: bool) -> Result<Self, WorksheetErrorCode> {
        if self.exceeds_off_axis_hyperbolic_limit() {
            return Ok(Self::new(0.0, 0.0, None));
        }
        let (sinh, cosh) = Self::hyperbolic_parts(self.re);
        if self.im == 0.0 {
            let real = if cosecant { sinh } else { cosh };
            if real == 0.0 {
                return Err(WorksheetErrorCode::Num);
            }
            return Ok(Self::quotient(excel_x87_recip(real), 0.0));
        }
        let (sin, cos) = complex_circular_parts(self.im);
        if self.re > 354.5 || self.re < -354.0 {
            // Beyond the doubled-real limit cosh x and |sinh x| are both e^|x| / 2, and the circular
            // parts are divided by it, as IMSEC and IMCSC do beyond |y| = 354: (cos y - i sgn(x) sin y)
            // for the secant; IMCSCH reverses both signs on this branch (dc-j9k.398),
            // (-sgn(x) cos y + i sin y).
            let half = cosh;
            let sign = self.re.signum();
            let (re, im) = if cosecant { (-sign * cos, sin) } else { (cos, -sign * sin) };
            return Ok(Self::quotient(excel_x87_div(re, half), excel_x87_div(im, half)));
        }
        let (real, imaginary, trig) = if cosecant {
            (sinh * cos, cosh * sin, sin)
        } else {
            (cosh * cos, sinh * sin, cos)
        };
        // Excel sums sinh(x)^2 and sin(y)^2 (cos(y)^2 for IMSECH),
        // dropping each term below 2^-1024 before the sum (dc-j9k.399).
        const MIN_SQUARE_FACTOR: f64 = 7.458340731200207e-155; // 2^-512
        // Keep binary64 precision in the tiny squares using their extended exponent range.
        let scale = if sinh.abs().max(trig.abs()) < 2.0 * MIN_SQUARE_FACTOR {
            1.0 / MIN_SQUARE_FACTOR
        } else {
            1.0
        };
        let square = |value: f64| {
            if value.abs() < MIN_SQUARE_FACTOR {
                0.0
            } else {
                let value = value * scale;
                value * value
            }
        };
        let denominator = square(sinh) + square(trig);
        if denominator == 0.0 {
            return Err(WorksheetErrorCode::Num);
        }
        Ok(Self::quotient(
            (real * scale / denominator) * scale,
            (-imaginary * scale / denominator) * scale,
        ))
    }
    pub(crate) fn power(self, exponent: f64) -> Result<Self, WorksheetErrorCode> {
        if self.re == 0.0 && self.im == 0.0 {
            if exponent < 0.0 {
                return Err(WorksheetErrorCode::Num);
            }
            if exponent == 0.0 {
                return Ok(Self::new(1.0, 0.0, None));
            }
            return Ok(Self::new(0.0, 0.0, None));
        }
        let on_axis = self.im == 0.0 || self.re == 0.0;
        // Off the axes either part's ratio to the other overflowing is #NUM! for every exponent
        // (Excel 20625, dc-j9k.594: 1e-300-1e9i, 1e300+1e-9i; 1e-300+1e8i still computes).
        if !on_axis && ((self.im / self.re).is_infinite() || (self.re / self.im).is_infinite()) {
            return Err(WorksheetErrorCode::Num);
        }
        // A positive real is raised as POWER raises it, at angle 0; every other operand takes
        // IMARGUMENT's angle, and where that is #DIV/0! (a real part dividing as zero) the power is
        // #NUM! (sweep280, Excel 16.0.20625, N3 = 2^-1023: IMPOWER(N3,1) is "0", IMPOWER(-N3,1) #NUM!).
        // Excel's overflow number is a positive real (sweep280, Excel 16.0.20625: IMPOWER(G2,0) is
        // "1" and IMPOWER(G2,-1) "0", as POWER(G2,0) and POWER(G2,-1) are 1 and 0).
        let positive_real = self.im == 0.0 && self.re.is_sign_positive();
        let argument = if positive_real {
            0.0
        } else {
            self.argument().map_err(|_| WorksheetErrorCode::Num)?
        };
        // Excel forms the squared modulus of every operand but a positive real and a pure
        // imaginary one: beyond the binary64 range it is #NUM! (Excel 20625, dc-j9k.490).
        let squares_modulus = !(self.re == 0.0 || positive_real);
        if squares_modulus && (self.re * self.re + self.im * self.im).is_infinite() {
            return Err(WorksheetErrorCode::Num);
        }
        // An angle `argument * n` that overflows binary64 decides before the magnitude: "0" for a
        // negative exponent and #NUM! for a positive one, whatever the modulus (Excel 16.0.20625
        // through Touchstone, dc-3gtyc, lane cbn1: IMPOWER(-0.49, -1e308) is "0" where -1e300 is
        // #NUM!; the edge is the double at which n * PI overflows, 0x7fd45f306dc9c882 -> c883).
        if (argument * exponent).is_infinite() {
            return if exponent < 0.0 {
                Ok(Self::new(0.0, 0.0, None))
            } else {
                Err(WorksheetErrorCode::Num)
            };
        }
        // The squared modulus drops a square below the binary64 normal range (Excel 20625,
        // dc-df5cy: "-1E-151+1E-154i" ^ 1 is "-9.99999500000375E-152+9.99999500000604E-155i").
        // A part that small stops counting in the modulus, though the angle keeps it; with both
        // dropped the modulus is zero, "0" for a positive exponent and #NUM! otherwise.
        let dropped = |part: f64| part != 0.0 && part * part < f64::MIN_POSITIVE;
        let mut modulus = self.abs();
        if squares_modulus && (dropped(self.re) || dropped(self.im)) {
            let square = |part: f64| if dropped(part) { 0.0 } else { part * part };
            modulus = (square(self.re) + square(self.im)).sqrt();
            if modulus == 0.0 {
                return if exponent > 0.0 {
                    Ok(Self::new(0.0, 0.0, None))
                } else {
                    Err(WorksheetErrorCode::Num)
                };
            }
        }
        // Off the axes too the magnitude is POWER's kernel (112 of 112 general-complex rows at
        // |n| up to 313.6, Excel 20625, dc-j9k.595; crt_pow matched 70).
        let scale = crate::ported::power_fn::power_kernel(modulus, exponent)
            .map_err(|_| WorksheetErrorCode::Num)?;
        // A fully underflowed magnitude is published before validating the angle.
        if scale == 0.0 {
            return Ok(Self::new(0.0, 0.0, None));
        }
        // The angle is IMARGUMENT's (`atan` of the part ratio with the quadrant offset), not
        // atan2: 602 of 602 random off-axis rows (Excel 20625, dc-j9k.595; atan2 matched 515).
        // The product is a stored x87 multiply (lane cbn1, dc-3gtyc: IMPOWER("i", n) isolates the
        // angle; at n = 2.7011... times powers of two Excel's angle was one ulp from the binary64
        // product, the double-rounded one matches: 1,800 of 1,800 rows on five bases, 5,487 of 5,487
        // fuzz rows, where the binary64 product had 1,717 and 5,484).
        let angle = crate::ported::excel_numeric::excel_x87_mul(argument, exponent);
        // Above 2^27 - 1 in magnitude the circular factors are not formed: both parts are the
        // magnitude times DBL_MAX, positive whatever the angle's sign, so a magnitude of 1 or more
        // is #NUM! when published (Excel 16.0.20625 through Touchstone, dc-3gtyc, lane cbn1:
        // IMPOWER(-0.99999999, 1e8) is e^-1 DBL_MAX in both parts, IMPOWER(-1, 1e8) #NUM!,
        // IMPOWER(-1.00000001, -2e8) 2.43291317108585E+307 in both; angles up to 2^27 - 1 compute).
        if angle.abs() > 134_217_727.0 {
            let part = scale * f64::MAX;
            return Ok(Self::new(part, part, None));
        }
        // Excel's circular argument reduction on and off the axes (dc-j9k.595), flushing
        // subnormal products to 0 before complex formatting (dc-j9k.645). Each part is a stored x87
        // product, as the angle is (dc-j9k.78; lane cbn1, run 7: IMPOWER(-1048576, -32.99999997019768)
        // publishes Excel's -2.09027314620027E-199 real part, the binary64 product ...026E-199;
        // found by lane fzb1's deep fuzzer).
        let (sine, cosine) = complex_circular_parts(angle);
        let flush = flush_subnormal;
        use crate::ported::excel_numeric::excel_x87_mul;
        Ok(Self::new(
            flush(excel_x87_mul(scale, cosine)),
            flush(excel_x87_mul(scale, sine)),
            None,
        ))
    }
}

/// Either sum can land on a binary64 midpoint after extended rounding.
/// Store the cubic correction before adding the fifth-order term (dc-07t5x, dc-nbc6p).
fn sinh_series(x: f64) -> f64 {
    let cubic = excel_x87_add(x, (x * x * x) / 6.0);
    excel_x87_add(cubic, (x * x * x * x * x) / 120.0)
}

/// `(cosh d, sinh d)` at IMTAN's and IMCOT's doubled imaginary part `d = 2y` (Excel 16.0.20625,
/// lane cbn1, dc-j9k.78): `1 + d^2/2` and the series `d + d^3/6 + d^5/120` up to |d| = 0.0001, the
/// series with the exponential's cosh up to 0.01, `(e -/+ 1/e) / 2` from `e = EXP(d)` below 20,
/// and `EXP(|d|) / 2` from 20, the bound IMSINH and IMCOSH have ([`ParsedComplex::hyperbolic_parts`]).
/// IMTAN took the runtime's cosh and sinh before: 55 recorded rows differed in the fifteenth digit.
/// IMCOT summed its series as `d + d^3 (1/6 + d^2/120)`: 13 of 14 recorded rows differed there.
fn double_angle_hyperbolic(doubled: f64) -> (f64, f64) {
    let magnitude = doubled.abs();
    if magnitude >= HYPERBOLIC_SINGLE_EXP_MIN {
        let half = crate::ported::exp_fn::exp_kernel(magnitude) / 2.0;
        if half.is_finite() {
            return (half, if doubled < 0.0 { -half } else { half });
        }
    }
    if magnitude <= HYPERBOLIC_COSH_SERIES_MAX {
        return (1.0 + (doubled * doubled) / 2.0, sinh_series(doubled));
    }
    let exponential = crate::ported::exp_fn::exp_kernel(doubled);
    // As in hyperbolic_parts, round the reciprocal in extended precision before
    // storing it. Subtraction in sinh can magnify a one-bit change (dc-j9k.78).
    let reciprocal = excel_x87_recip(exponential);
    let sinh = if magnitude <= 0.01 {
        sinh_series(doubled)
    } else {
        (exponential - reciprocal) / 2.0
    };
    ((exponential + reciprocal) / 2.0, sinh)
}

pub(crate) fn normalize_zero(n: f64) -> f64 {
    if n == 0.0 { 0.0 } else { n }
}
/// Excel's complex coefficient rendering, observed on builds 20430 and 20527 through Value2 inputs:
/// 15 significant decimal digits via `ExactDecimal::fifteen_x87(n, true)` (`frexp`-based
/// `e_est = floor(k / 3.3219)`, low-nibble-first 64-bit chain, `* 10` loop, exact half-up ties,
/// and the `k = -485, -970` sliver 16-digit binary64 re-scale), fixed notation while the unsigned
/// result fits in 21 characters, otherwise scientific notation. No near-integer snapping is applied.
pub(crate) fn number_to_excel_text(n: f64) -> Result<String, WorksheetErrorCode> {
    if n == 0.0 {
        return Ok("0".to_string());
    }
    // The exact maximum finite magnitude is rejected; its immediate finite neighbors are
    // admitted. This is an observed admission boundary, not an inferred internal mechanism.
    if !n.is_finite() || n.abs() == f64::MAX {
        return Err(WorksheetErrorCode::Num);
    }

    let sign = if n < 0.0 { "-" } else { "" };
    let exact = crate::decimal::ExactDecimal::fifteen_x87(n, true)
        .expect("finite non-zero complex coefficient");
    let digits = exact.coefficient.digits();
    let scale = exact.exponent;
    let decimal = format!("{digits}e{scale}");
    let rounded: f64 = decimal
        .parse()
        .expect("finite-input decimal representation");
    // Rounding MIN_POSITIVE to 15 digits crosses below the normal range. Excel publishes
    // signed text zero for that coefficient without deleting its component from the result.
    if rounded < f64::MIN_POSITIVE {
        return Ok(format!("{sign}0"));
    }
    // Do not reject a decimal that rounds above binary64's range. For MAX-1 ULP, Excel
    // legitimately publishes 1.79769313486232E+308 even though reparsing it overflows.
    let exponent = scale + digits.len() as i32 - 1;
    let decimal_pos = exponent + 1;
    let mut out = if decimal_pos <= 0 {
        format!("0.{}{}", "0".repeat((-decimal_pos) as usize), digits)
    } else if decimal_pos as usize >= digits.len() {
        format!(
            "{}{}",
            digits,
            "0".repeat(decimal_pos as usize - digits.len())
        )
    } else {
        let split = decimal_pos as usize;
        format!("{}.{}", &digits[..split], &digits[split..])
    };

    if let Some(dot) = out.find('.') {
        while out.ends_with('0') {
            out.pop();
        }
        if out.len() == dot + 1 {
            out.pop();
        }
    }

    if out.len() > 21 {
        let mantissa = format!("{}.{}", &digits[..1], &digits[1..]);
        let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
        out = format!("{mantissa}E{exponent:+03}");
    }
    Ok(format!("{sign}{out}"))
}
pub(crate) fn format_complex_text(
    value: ParsedComplex,
    suffix: char,
) -> Result<String, WorksheetErrorCode> {
    let re = normalize_zero(value.re);
    let im = normalize_zero(value.im);
    if im == 0.0 {
        return number_to_excel_text(re);
    }
    let coeff = if im.abs() == 1.0 {
        String::new()
    } else {
        number_to_excel_text(im.abs())?
    };
    if re == 0.0 {
        if im < 0.0 {
            Ok(format!("-{}{suffix}", coeff))
        } else {
            Ok(format!("{}{suffix}", coeff))
        }
    } else {
        let sign = if im < 0.0 { '-' } else { '+' };
        Ok(format!(
            "{}{sign}{}{suffix}",
            number_to_excel_text(re)?,
            coeff
        ))
    }
}

// The retained complex-axis controls use the scalar circular kernels' admitted
// magnitude boundary, while hyperbolic factors retain exponential cancellation.
pub(crate) fn complex_circular_parts(real: f64) -> (f64, f64) {
    if real.abs() >= 134_217_728.0 {
        (f64::NAN, f64::NAN)
    } else {
        (
            crate::ported::excel_numeric::excel_sin(real),
            crate::ported::excel_numeric::excel_cos(real),
        )
    }
}

/// Numeric argument coercion for a coefficient outside the decimal grammar.
pub(crate) type CoefficientReader<'a> = &'a mut dyn FnMut(&str) -> Option<f64>;

pub(crate) fn parse_real_number(text: &str) -> Option<f64> {
    parse_real_number_with(text, &mut |_| None)
}

/// The leading sign belongs to the complex expression. Keep any space
/// after it: numeric coercion reads " 1%" but rejects " 1/2" (dc-3k5n).
fn parse_real_number_with(text: &str, reader: CoefficientReader<'_>) -> Option<f64> {
    let (negative, rest) = match text.strip_prefix(['+', '-']) {
        Some(rest) => (text.starts_with('-'), rest),
        None => (false, text),
    };
    if rest.trim_matches(' ').is_empty() {
        return None;
    }
    let value = decimal_coefficient(rest).or_else(|| reader(rest))?;
    Some(if negative { 0.0 - value } else { value })
}

/// The imaginary part can carry a second sign (dc-bykyx). It is part
/// of the number being coerced, so "1+-2i" reads but "1+-1/2i" fails.
fn decimal_coefficient(text: &str) -> Option<f64> {
    let trimmed = text.trim_matches(' ');
    let unsigned = trimmed.strip_prefix(['+', '-']).unwrap_or(trimmed).trim_start_matches(' ');
    let value = parse_ascii_decimal_15(unsigned)?;
    Some(if trimmed.starts_with('-') { 0.0 - value } else { value })
}

/// Excel 20625 (dc-3k5n) scans only the first coefficient for the
/// separating sign. An E there must introduce an exponent digit or
/// sign, even in a month name: "Feb 1" fails but "1+Feb 1i" reads.
/// After the separator the entire remaining text is one coefficient,
/// including any date separators in "1+2020-01-16i".
fn first_coefficient_end(body: &str) -> Option<usize> {
    let bytes = body.as_bytes();
    let mut at = usize::from(body.starts_with(['+', '-']));
    while at < bytes.len() {
        match bytes[at] {
            b'+' | b'-' => break,
            b'e' | b'E' => match bytes.get(at + 1)? {
                b'+' | b'-' => at += 1,
                b'0'..=b'9' => {}
                _ => return None,
            },
            _ => {}
        }
        at += 1;
    }
    Some(at)
}

/// The unit alone is 1 only when nothing stands between its sign and the `i`: "1+i", "+i" and
/// "1 +i" read, while "1+ i" and "+ i" are #NUM!, though "1+ 2i" reads 2 (Excel 16.0.20625,
/// sweep280 GRAMMAR: 132 texts). A space is a coefficient, and one that is not a number.
fn parse_imag_coeff_with(text: &str, reader: CoefficientReader<'_>) -> Option<f64> {
    match text {
        "" | "+" => Some(1.0),
        "-" => Some(-1.0),
        _ => parse_real_number_with(text, reader),
    }
}

pub(crate) fn parse_complex_text(raw: &str) -> Option<ParsedComplex> {
    parse_complex_text_with(raw, &mut |_| None)
}

pub(crate) fn parse_complex_text_with(raw: &str, reader: CoefficientReader<'_>) -> Option<ParsedComplex> {
    let text = raw.trim_matches(' ');
    let suffix = text.chars().last().filter(|c| matches!(c, 'i' | 'j'));
    let body = if suffix.is_some() { &text[..text.len() - 1] } else { text };
    let (first, rest) = body.split_at(first_coefficient_end(body)?);
    let (re, im) = match (suffix, rest.is_empty()) {
        (None, false) => return None,
        (None, true) => (parse_real_number_with(first, reader)?, 0.0),
        (Some(_), true) => (0.0, parse_imag_coeff_with(first, reader)?),
        (Some(_), false) => (parse_real_number_with(first, reader)?, parse_imag_coeff_with(rest, reader)?),
    };
    Some(ParsedComplex::new(re, im, suffix))
}

pub(crate) fn suffix_from_operands(values: &[ParsedComplex]) -> Result<char, WorksheetErrorCode> {
    let mut suffix = None;
    for value in values {
        if let Some(ch) = value.suffix {
            match suffix {
                None => suffix = Some(ch),
                Some(current) if current == ch => {}
                Some(_) => return Err(WorksheetErrorCode::Value),
            }
        }
    }
    Ok(suffix.unwrap_or('i'))
}



