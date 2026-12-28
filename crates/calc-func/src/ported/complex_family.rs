//! The complex-number engineering functions' arithmetic, parsing and text rendering, ported from
//! OxFunc functions/complex_family.rs; the argument reading lives in the engineering family.

use calc_value::SameBits as _;
use crate::ported::excel_numeric::{
    excel_sqrt_staged, excel_x87_add, excel_x87_div, excel_x87_mul, excel_x87_recip, excel_x87_sub,
};
use crate::value::WorksheetErrorCode;

fn flush_subnormal(value: f64) -> f64 {
    if value.is_subnormal() { 0.0 } else { value }
}

/// A product of two parts, the x87 product stored: below the normal range it is +0
/// (NUM.SUBNORMAL.PRODUCT-ORDER), while a sum, difference or negation keeps its subnormal, which the
/// text shows as 0 or -0 (sweep280, Excel 16.0.20625, N3 = 2^-1023 computed in a cell: IMSIN(-N3),
/// IMSINH(-N3), IMCOSH("1e-200+1e-120i") and IMSQRT("1+3e-308i") have no such part, "0", "0", "1"
/// and "1"; IMSUM(-N3,"2i"), IMSUB(0,N3), IMCONJUGATE(-N3) and IMTAN(-N3) keep it, "-0+2i" and
/// "-0"). The product rounds twice, as every other product of these functions does: IMSQRT's radius
/// times its circular parts and IMSINH's and IMCOSH's hyperbolic times circular parts (sweep280 money
/// r6 CX1-CX3, Excel 16.0.20625: 40 IMSQRT and 30 IMSINH/IMCOSH operands where the binary64 product
/// gives other 15 digits, all as the x87 one).
fn product(a: f64, b: f64) -> f64 {
    flush_subnormal(excel_x87_mul(a, b))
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

/// Whether a coefficient has the decimal grammar's shape, whatever its range: digits with at most one
/// point and an optional exponent with its sign. One of that shape the grammar does not read is past
/// the range (#NUM!, "1e-400", "1e309"); any other is read as numeric text is, a date or a time too.
pub(crate) fn decimal_shaped(text: &str) -> bool {
    let text = text.trim_matches(' ');
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent.strip_prefix(['+', '-']).unwrap_or(exponent))),
        None => (text, None),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    !(whole.is_empty() && fraction.is_empty())
        && digits(whole)
        && digits(fraction)
        && exponent.is_none_or(|exponent| !exponent.is_empty() && digits(exponent))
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
        // "4E-308"), while a sum or difference keeps its subnormal, also into the next factor (whole r12
        // c1: IMPRODUCT("2.9e-154+3e-154i","1e-154+1e-154i") is "-0+5.9E-308i", with a third factor 1e10
        // "-1E-299+5.9E-298i", with 1 "5.9E-308i", the product -1E-309 then +0).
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
        // imaginary residual in (3e150+4e150i)/(3e150+4e150i). Every step is an x87 operation
        // stored to binary64, as in IMPRODUCT and IMABS, the ratio and the products below the normal
        // range 0 (dc-j9k.682, .837; sweep280, Excel 16.0.20625, r3/DIVX: 13 of 13 operands chosen
        // where a binary64 ratio, products and sums before the x87 quotients give other digits, which
        // matched none). A denominator past the largest double is #NUM!, as a quotient past it is:
        // IMDIV("9.5e307","9.5e307+9.5e307i") (sweep280 cfr2 09, Excel 16.0.20625).
        let product = |value, ratio| flush_subnormal(excel_x87_mul(value, ratio));
        let (re, im) = if other.re.abs() >= other.im.abs() {
            let ratio = flush_subnormal(excel_x87_div(other.im, other.re));
            let denominator = excel_x87_add(other.re, product(other.im, ratio));
            if !denominator.is_finite() {
                return Err(WorksheetErrorCode::Num);
            }
            (
                excel_x87_div(excel_x87_add(self.re, product(self.im, ratio)), denominator),
                excel_x87_div(excel_x87_sub(self.im, product(self.re, ratio)), denominator),
            )
        } else {
            let ratio = flush_subnormal(excel_x87_div(other.re, other.im));
            let denominator = excel_x87_add(other.im, product(other.re, ratio));
            if !denominator.is_finite() {
                return Err(WorksheetErrorCode::Num);
            }
            (
                excel_x87_div(excel_x87_add(product(self.re, ratio), self.im), denominator),
                excel_x87_div(excel_x87_sub(product(self.im, ratio), self.re), denominator),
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
        let large = re.larger(im);
        let ratio = excel_x87_div(re.smaller(im), large);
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
        // Excel's number past the largest double is past every limit with its sign: IMEXP(-E1) is "0"
        // and IMEXP(E1) #NUM!, as IMEXP("709.8") is (sweep280 money r5 IMEXP, Excel 16.0.20625).
        let re = super::real_policy::beyond_every_number(self.re);
        let flush = flush_subnormal;
        let s = if re > super::real_policy::ENGINEERING_EXP_LIMIT {
            f64::MAX
        } else {
            flush(crate::ported::excel_numeric::excel_exp(re))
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
    /// The two parts' squares as IMLN, IMPOWER and IMSQRT form them: x87 products stored to binary64, a
    /// square below the normal range 0.
    fn squares(self) -> (f64, f64) {
        let square = |x: f64| flush_subnormal(excel_x87_mul(x, x));
        (square(self.re), square(self.im))
    }
    /// |z| as IMLN and IMPOWER form it off the axes, and IMSQRT's radius squared: the x87 root of the
    /// x87 sum of the [`Self::squares`], each stored, so a square below the normal range stops counting
    /// and an overflowing one makes it infinite (sweep280, Excel 16.0.20625, r3/LN1, LN2, SQ, PW: 600 of
    /// 600 random IMLN operands, 300 of them within 1e-3 of |z| = 1, then 51 of 51 chosen where x87 and
    /// binary64 squares differ, in IMLN and IMSQRT alike, and 651 of 651 IMPOWER rows; the runtime's
    /// hypot held 573 of the 600 and 0 of the 51, binary64 squares with an x87 root 600 and 0, IMABS's
    /// scaled form 474 and 14, and in IMPOWER 581, 605 and 465 of the 651).
    fn modulus(self) -> f64 {
        let (re, im) = self.squares();
        excel_sqrt_staged(excel_x87_add(re, im))
    }
    pub(crate) fn ln(self) -> Result<Self, WorksheetErrorCode> {
        // On an axis the magnitude is the part's, the real route (IMLN("1e-300") = -690.78); off them it
        // is the modulus, and one that is 0 or infinite is #NUM! (dc-j9k.175, dc-krfr5: a part whose
        // square is below the normal range stops counting, IMLN("-3.4085115977066143E-152
        // +1.8264422038020692E-157i") has real part ln 3.4085115977066143E-152).
        let mag = if self.im == 0.0 {
            self.re.abs()
        } else if self.re == 0.0 {
            self.im.abs()
        } else {
            self.modulus()
        };
        if mag == 0.0 || !mag.is_finite() {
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
        // The radius is the root of the modulus ([`Self::modulus`]). A sum of finite squares that
        // overflows publishes zero, an overflowing square #NUM! (W111 term/sum controls).
        let (re_square, im_square) = self.squares();
        let sum = excel_x87_add(re_square, im_square);
        if re_square.is_finite() && im_square.is_finite() && sum.is_infinite() {
            return Self::new(0.0, 0.0, None);
        }
        let radius = excel_sqrt_staged(excel_sqrt_staged(sum));
        // IMSQRT publishes angle zero for the argument primitive's zero/ratio errors;
        // IMARGUMENT exposes #DIV/0! for those same input boundaries.
        let argument = self.argument().unwrap_or(0.0);
        // The half angle is a stored quotient, +0 below the normal range as every product is:
        // IMSQRT("1e100+3e-208i") is "1E+50", its angle 3E-308 halved (sweep280 cfr2 09).
        let angle = flush_subnormal(excel_x87_div(argument, 2.0));
        Self::new(
            product(radius, crate::ported::excel_numeric::excel_cos(angle)),
            product(radius, crate::ported::excel_numeric::excel_sin(angle)),
            None,
        )
    }
    /// `(cosh y, sinh y)` as IMSIN and IMCOS, the Analysis ToolPak's, form them: `(e + 1/e) / 2` and
    /// `(e - 1/e) / 2` from `e = EXP(y)`, binary64 sums and no series, so a small y cancels
    /// (IMSIN("0+1e-16i") is "0"); Excel 2013's functions have their own helper ([`hyperbolic`]). That exponential has IMEXP's range: above 709.7, or with e below the normal range
    /// (so that 1/e overflows), the function is #NUM! (sweep280, Excel 16.0.20625: "0.5+709.7i" computes
    /// and "0.5+709.70000000001i" is #NUM!; "0.5-708.396418532264i" computes and ...265i, where e^y
    /// falls below 2^-1022, is #NUM!; 0, 0.5 and 1e-10 real parts alike).
    fn toolpak_hyperbolic_parts(self) -> Result<(f64, f64), WorksheetErrorCode> {
        let positive = crate::ported::exp_fn::exp_kernel(self.im);
        if self.im > super::real_policy::ENGINEERING_EXP_LIMIT || positive < f64::MIN_POSITIVE {
            return Err(WorksheetErrorCode::Num);
        }
        let negative = crate::ported::excel_numeric::excel_x87_recip(positive);
        Ok(((positive + negative) / 2.0, (positive - negative) / 2.0))
    }
    pub(crate) fn sin(self) -> Result<Self, WorksheetErrorCode> {
        let (sin, cos) = complex_circular_parts(self.re);
        let (cosh, sinh) = self.toolpak_hyperbolic_parts()?;
        Ok(Self::new(product(sin, cosh), product(cos, sinh), None))
    }
    pub(crate) fn cos(self) -> Result<Self, WorksheetErrorCode> {
        let (sin, cos) = complex_circular_parts(self.re);
        let (cosh, sinh) = self.toolpak_hyperbolic_parts()?;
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
        self.double_angle_quotient(false)
    }
    /// IMTAN (`cotangent` false) and IMCOT off the real axis: `(sin 2x + i sinh 2y) / (cosh 2y + cos 2x)`
    /// and `(sin 2x - i sinh 2y) / (cosh 2y - cos 2x)`, the denominator the stored `cosh 2y + 1` less the
    /// circular square `2 sin^2 x` (`2 cos^2 x`), an x87 product stored as IMSEC and IMCSC store theirs,
    /// and the numerator's `sin 2x` the stored x87 product `2 sin x cos x` (eng19; sweep280, Excel
    /// 16.0.20625, r3/HYP: 300 of 300 random IMTAN and IMCOT operands; a binary64 square held 300 and
    /// 299, the small-z IMCOT cancellation at "-0.0179672422782141-0.00859430750884904i" telling them
    /// apart). The hyperbolic parts are [`circular_hyperbolic`]'s of 2y. `cosh 2y + 1` is an x87 sum (no
    /// operand of 600,000 with 4.5 < |y| < 44.5 publishes other digits with a binary64 one, sweep280 money
    /// r6), and both quotients are stored, 0 below the normal range, as IMDIV's are.
    fn double_angle_quotient(self, cotangent: bool) -> Result<Self, WorksheetErrorCode> {
        let (sin, cos) = complex_circular_parts(self.re);
        let (sinh_double, cosh_double) = circular_hyperbolic(2.0 * self.im);
        let circular = if cotangent { cos } else { sin };
        let denom = excel_x87_sub(excel_x87_add(cosh_double, 1.0), excel_x87_mul(2.0 * circular, circular));
        if denom == 0.0 {
            return Err(WorksheetErrorCode::Num);
        }
        let re = excel_x87_div(excel_x87_mul(2.0 * sin, cos), denom);
        let im = if cotangent { -sinh_double } else { sinh_double };
        Ok(Self::quotient(re, excel_x87_div(im, denom)))
    }
    /// Off-axis overflow-avoidance branch for `x > 709.0 || x < -708.0` (matching the
    /// `2y > 709.0 || 2y < -708.0` threshold of `IMTAN`/`IMCOT`): Excel computes
    /// `EXP(|x| + LN(cos(y)/2))` and `EXP(|x| + LN(sin(y)/2))` without `abs()`, so
    /// non-positive `cos(y)` or `sin(y)` produces `NaN` (`#NUM!`). Each half is a stored quotient, +0
    /// below the normal range as every other one here is, so its logarithm is #NUM! too (sweep280,
    /// Excel 16.0.20625, whole r12 s10 and c1: IMSINH("709.5+3e-308i"), "709.1+4.4e-308i" and
    /// IMCOSH("-708.5+4.4e-308i") are #NUM!, "709.5+4.46e-308i" and "-708.5+4.46e-308i" compute).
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
            // x87 sums, as the rest; no operand of 600,000 near |x| = 709 to 719 publishes other
            // digits with a binary64 sum (sweep280 money r6).
            let half = |t: f64| log_pos(flush_subnormal(t / 2.0));
            let re_mag = crate::ported::exp_fn::exp_kernel(excel_x87_add(ax, half(cos_im)));
            let im_mag = crate::ported::exp_fn::exp_kernel(excel_x87_add(ax, half(sin_im)));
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
        let (sinh_re, cosh_re) = hyperbolic(self.re);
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
        let (sinh_re, cosh_re) = hyperbolic(self.re);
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
        self.double_angle_quotient(true)
    }
    pub(crate) fn sec(self) -> Result<Self, WorksheetErrorCode> {
        if self.im == 0.0 {
            let real = crate::ported::sec::sec_kernel(self.re)?;
            return Ok(Self::new(real, 0.0, None));
        }
        // IMCSC's form with cos for sin (dc-f566q, Excel 16.0.20625 through Touchstone, lane cbn1:
        // 1,501 of 1,507 random operands, where 1/cos(z) held 737). Past the imaginary limit of IMTAN,
        // y > 354.5 or y < -354, the circular parts are divided by e^|y| / 2 (sweep280 money r6 CX1,
        // CX3: 16 operands with 354 < |y| <= 354.5 where a limit of |y| = 354 gives other digits).
        if self.tangent_imaginary_limit().is_some() {
            return self.circular_reciprocal(false);
        }
        crate::ported::real_policy::ExcelRealPolicy::CIRCULAR_TRIG.check_arg(self.re)?;
        let (sin, cos) = complex_circular_parts(self.re);
        let (sinh, cosh) = circular_hyperbolic(self.im);
        let cosh_double = circular_hyperbolic(2.0 * self.im).1;
        let denom = Self::reciprocal_denominator(cosh_double, cos);
        if denom == 0.0 {
            return Err(WorksheetErrorCode::Num);
        }
        Ok(Self::quotient(
            excel_x87_mul(cos, excel_x87_div(cosh, denom)),
            excel_x87_mul(sin, excel_x87_div(sinh, denom)),
        ))
    }
    pub(crate) fn csc(self) -> Result<Self, WorksheetErrorCode> {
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
        if self.tangent_imaginary_limit().is_some() {
            return self.circular_reciprocal(true);
        }
        crate::ported::real_policy::ExcelRealPolicy::CIRCULAR_TRIG.check_arg(self.re)?;
        let (sin, cos) = complex_circular_parts(self.re);
        let (sinh, cosh) = circular_hyperbolic(self.im);
        let cosh_double = circular_hyperbolic(2.0 * self.im).1;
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
    // `(cosh 2y - 1) / 2 + c^2`, sinh^2 y plus the circular square, each step an x87 one stored. Near
    // a binary64 midpoint the square rounds twice, visible even for cosh(2y) = 1 (dc-f566q,
    // Touchstone 16.0.20625.20206, IMSEC("3.7554931640625+1E-9i")); the difference is an x87 one too,
    // as in IMTAN (no operand of 600,000 publishes other digits with a binary64 one, sweep280 money r6).
    fn reciprocal_denominator(cosh_double: f64, circular: f64) -> f64 {
        let square = excel_x87_mul(circular, circular);
        excel_x87_add(excel_x87_sub(cosh_double, 1.0) / 2.0, square)
    }

    /// IMSEC (`cosecant` false) and IMCSC past y = 354.5 or -354: cosh y and |sinh y| are both e^|y| / 2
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
        let (sinh, cosh) = hyperbolic(self.re);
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
        // `(cosh x cos y - i sinh x sin y) / (sinh^2 x + cos^2 y)` for the secant and
        // `(sinh x cos y - i cosh x sin y) / (sinh^2 x + sin^2 y)` for the cosecant, each product, the
        // sum and the quotients x87 operations stored to binary64, as IMSEC's and IMCSC's are (sweep280,
        // Excel 16.0.20625, r3/HYP, HYPY: 300 of 300 random operands each, then 52 of 52 chosen where
        // binary64 steps give other digits, which matched none).
        let (real, imaginary, trig) = if cosecant {
            (excel_x87_mul(sinh, cos), excel_x87_mul(cosh, sin), sin)
        } else {
            (excel_x87_mul(cosh, cos), excel_x87_mul(sinh, sin), cos)
        };
        // Each square is formed doubled, (2v)^2, an x87 product stored, 0 below the normal range, and
        // the numerators are 4 times theirs: a part below 2^-512 then drops out of the sum, and (2 sinh x)^2
        // overflows just past x = 354.5, the limit above (dc-j9k.399: IMCSCH("7.45E-155+7.45E-155i") is
        // #NUM!, "7.47E-155+7.47E-155i" 6.69344042838019E+153-6.69344042838019E+153i; sweep280 money r6:
        // 600,000 operands with both parts from 1E-155 to 1E-154 publish the same digits as the
        // scaled squares this replaces).
        let square = |value: f64| flush_subnormal(excel_x87_mul(2.0 * value, 2.0 * value));
        let denominator = excel_x87_add(square(sinh), square(trig));
        if denominator == 0.0 {
            return Err(WorksheetErrorCode::Num);
        }
        Ok(Self::quotient(
            excel_x87_div(4.0 * real, denominator),
            excel_x87_div(-4.0 * imaginary, denominator),
        ))
    }
    pub(crate) fn power(self, exponent: f64) -> Result<Self, WorksheetErrorCode> {
        // Zero to a positive power is 0, to any other #NUM! (IMPOWER(0,0) and IMPOWER(J9,J9) of blank
        // cells are #NUM!).
        if self.re == 0.0 && self.im == 0.0 {
            return if exponent > 0.0 { Ok(Self::new(0.0, 0.0, None)) } else { Err(WorksheetErrorCode::Num) };
        }
        // A positive real is raised as POWER raises it, at angle 0; every other operand takes
        // IMARGUMENT's angle, and where that is #DIV/0! (a real part dividing as zero, or a ratio of
        // the imaginary to the real part past the double range) the power is #NUM! (sweep280, Excel
        // 16.0.20625, N3 = 2^-1023: IMPOWER(N3,1) is "0", IMPOWER(-N3,1) #NUM!; dc-j9k.594:
        // "1e-300-1e9i" is #NUM!, "1e-300+1e8i" computes). The other ratio does not count:
        // IMPOWER("1e150+1e-160i",1) is "1E+150" and "1e300+1e-9i" is #NUM! for its modulus
        // (sweep280 cfr2 09).
        // Excel's overflow number is a positive real (sweep280, Excel 16.0.20625: IMPOWER(G2,0) is
        // "1" and IMPOWER(G2,-1) "0", as POWER(G2,0) and POWER(G2,-1) are 1 and 0); the negative one is
        // not, its argument is #DIV/0! (sweep280 cfr2 S10, C15 = ROUND(-8E+307*2,-308): IMPOWER(C15,0),
        // IMPOWER(C15,-1) and IMPOWER(C15,-1.5) are #NUM!, IMARGUMENT(C15) #DIV/0!), which is why the
        // test is the sign bit and not `re >= 0`.
        let positive_real = self.im == 0.0 && self.re.is_sign_positive();
        let argument = if positive_real {
            0.0
        } else {
            self.argument().map_err(|_| WorksheetErrorCode::Num)?
        };
        // A positive real and a pure imaginary operand are raised from the part's magnitude; every other
        // one from the modulus ([`Self::modulus`]), which is #NUM! beyond the binary64 range (Excel 20625,
        // dc-j9k.490) and drops a square below the normal range (dc-df5cy: "-1E-151+1E-154i" ^ 1 is
        // "-9.99999500000375E-152+9.99999500000604E-155i"), though the angle keeps that part.
        let modulus = if positive_real {
            self.re
        } else if self.re == 0.0 {
            self.im.abs()
        } else {
            self.modulus()
        };
        if modulus.is_infinite() {
            return Err(WorksheetErrorCode::Num);
        }
        // An angle `argument * n` that overflows binary64 decides before the magnitude: "0" for a
        // negative exponent and #NUM! for a positive one, whatever the modulus (Excel 16.0.20625
        // through Touchstone, dc-3gtyc, lane cbn1: IMPOWER(-0.49, -1e308) is "0" where -1e300 is
        // #NUM!; the edge is the double at which n * PI overflows, 0x7fd45f306dc9c882 -> c883). It decides
        // before a zero modulus too: IMPOWER("-1e-200+1e-200i",-(2^1023)), both squares dropped, is "0"
        // (sweep280 cfr2 S10).
        let angle = crate::ported::excel_numeric::excel_x87_mul(argument, exponent);
        if angle.is_infinite() {
            return if exponent < 0.0 {
                Ok(Self::new(0.0, 0.0, None))
            } else {
                Err(WorksheetErrorCode::Num)
            };
        }
        // With both squares dropped the modulus is zero: "0" for a positive exponent and #NUM! otherwise.
        if modulus == 0.0 {
            return if exponent > 0.0 { Ok(Self::new(0.0, 0.0, None)) } else { Err(WorksheetErrorCode::Num) };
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
        // Above 2^27 - 1 in magnitude the circular factors are not formed: both parts are the
        // magnitude times DBL_MAX, positive whatever the angle's sign, so a magnitude of 1 or more
        // is #NUM! when published (Excel 16.0.20625 through Touchstone, dc-3gtyc, lane cbn1:
        // IMPOWER(-0.99999999, 1e8) is e^-1 DBL_MAX in both parts, IMPOWER(-1, 1e8) #NUM!,
        // IMPOWER(-1.00000001, -2e8) 2.43291317108585E+307 in both; angles up to 2^27 - 1 compute).
        if angle.abs() > 134_217_727.0 {
            let part = excel_x87_mul(scale, f64::MAX);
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

/// `(sinh t, cosh t)` as Excel's complex functions of Excel 2013 form them, one helper for all eight
/// (dc-ymjf.2.139): from 20 up `EXP(|t|) / 2` for both, infinite past EXP's range (and so for Excel's
/// overflow number, beyond every limit: IMSECH(710), IMCSCH(1E+300) and IMSECH(G2) are "0"); below it
/// `em = EXP(-t)` and its x87 reciprocal `inv`, `sinh = (inv - em) / 2` and `cosh = (inv + em) / 2`, each
/// sum and difference an x87 one stored, with the series `t + t^3/6 + t^5/120` for sinh up to |t| = 0.01
/// and `1 + t^2/2` for cosh up to 0.0001. IMSINH, IMCOSH, IMSECH and IMCSCH take it at x; IMSEC, IMCSC,
/// IMTAN and IMCOT at -y, as hyperbolic functions of iz = -y + ix ([`circular_hyperbolic`]). Sweep280,
/// Excel 16.0.20625, r3/HYP, 300 fresh random operands per function, the hyperbolic argument up to 22:
/// EXP(-t) matched 300 of 300 in each of the eight, EXP(+t) 263 to 268 in the four of x and 300 in the
/// four of y (where -t = y), so the circular functions' EXP(+y) of before is this helper at -y.
fn hyperbolic(t: f64) -> (f64, f64) {
    let magnitude = t.abs();
    if !(magnitude < 20.0) {
        let half = crate::ported::exp_fn::exp_kernel(magnitude) / 2.0;
        let half = if half.is_finite() { half } else { f64::INFINITY };
        return (if t < 0.0 { -half } else { half }, half);
    }
    let em = crate::ported::exp_fn::exp_kernel(-t);
    let inv = excel_x87_recip(em);
    let sinh = if magnitude <= 0.01 { sinh_series(t) } else { excel_x87_sub(inv, em) / 2.0 };
    let cosh = if magnitude <= 0.0001 { excel_x87_add(1.0, (t * t) / 2.0) } else { excel_x87_add(inv, em) / 2.0 };
    (sinh, cosh)
}

/// `(sinh y, cosh y)` as the circular functions IMSEC, IMCSC, IMTAN and IMCOT take them: the
/// [`hyperbolic`] parts at -y, the sinh's sign turned back.
fn circular_hyperbolic(y: f64) -> (f64, f64) {
    let (sinh, cosh) = hyperbolic(-y);
    (-sinh, cosh)
}

/// Either sum can land on a binary64 midpoint after extended rounding.
/// Store the cubic correction before adding the fifth-order term (dc-07t5x, dc-nbc6p).
fn sinh_series(x: f64) -> f64 {
    let cubic = excel_x87_add(x, (x * x * x) / 6.0);
    excel_x87_add(cubic, (x * x * x * x * x) / 120.0)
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
    // The largest double, of either sign, is the overflow value the complex functions saturate to
    // (IMEXP, IMPOWER above), and a part that is it is #NUM!, its neighbours below are written out
    // (Excel 16.0.20625, sweep280 whole r13 S19 and f1: COMPLEX(DBL_MAX,0), COMPLEX(-DBL_MAX,0),
    // COMPLEX(0,DBL_MAX), COMPLEX(1,-DBL_MAX) and IMSUM(COMPLEX(DBL_MAX-2^971,0),COMPLEX(2^971,0))
    // are #NUM!, COMPLEX(DBL_MAX-2^971,0) "1.79769313486232E+308" with either sign).
    if !n.is_finite() || n.abs() == f64::MAX {
        return Err(WorksheetErrorCode::Num);
    }

    let sign = if n < 0.0 { "-" } else { "" };
    let exact = crate::decimal::ExactDecimal::fifteen_x87(n, true);
    let digits = exact.coefficient.digits();
    let scale = exact.exponent;
    let decimal = format!("{digits}e{scale}");
    let rounded: f64 = decimal
        .parse()
        .expect("finite-input decimal representation");
    // The fifteen-digit reading is a double: below the normal range it is 0, kept with its sign
    // and its part's place (Excel 16.0.20625, sweep280 whole r13 S19 and f1: with m the smallest
    // normal double, COMPLEX(m*(1+7*2^-52),0) "0" and COMPLEX(m*(1+8*2^-52),0)
    // "2.22507385850721E-308"; COMPLEX(-m*(1+7*2^-52),1) "-0+i", COMPLEX(1,-m*(1+7*2^-52)) "1-0i").
    // A reading past the largest double is written out (DBL_MAX-2^971 above).
    if rounded < f64::MIN_POSITIVE {
        return Ok(format!("{sign}0"));
    }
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

    // The fifteen digits carry no trailing zero (`fifteen_x87` normalises them), so neither form
    // has one to drop. Fixed notation holds while the unsigned text fits in 21 characters (Excel
    // 16.0.20625, sweep280 whole r13 S19: COMPLEX(-1E+20,0) "-100000000000000000000",
    // COMPLEX(1E-19,-1E-20) "0.0000000000000000001-1E-20i").
    if out.len() > 21 {
        let mantissa = format!("{}.{}", &digits[..1], &digits[1..]);
        let mantissa = mantissa.trim_end_matches('.');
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
    // A unit coefficient is dropped when the part is exactly one, before the fifteen-digit
    // reading (Excel 16.0.20625, sweep280 whole r13 S19: COMPLEX(0,1+2^-52) "1i",
    // COMPLEX(3,-1-2^-52) "3-1i").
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
    // Outside the admitted range, Excel's overflow number (a NaN) too, neither part is a number.
    if !(real.abs() < 134_217_728.0) {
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
    let read = raw.split('\0').next().unwrap_or_default();
    let text = read.trim_matches(' ');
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

#[cfg(test)]
mod format_tests {
    use super::{ParsedComplex, format_complex_text, number_to_excel_text};

    fn text(re: f64, im: f64) -> String {
        format_complex_text(ParsedComplex::new(re, im, None), 'i').unwrap()
    }

    // Excel 16.0.20625, sweep280 whole r13 S19.
    #[cfg_attr(not(target_arch = "wasm32"), test)]
    #[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
    fn complex_text_follows_excels_recorded_answers() {
        let m = f64::MIN_POSITIVE;
        assert_eq!(text(m * (1.0 + 7.0 * f64::EPSILON), 0.0), "0");
        assert_eq!(text(m * (1.0 + 8.0 * f64::EPSILON), 0.0), "2.22507385850721E-308");
        assert_eq!(text(-m * (1.0 + 7.0 * f64::EPSILON), 1.0), "-0+i");
        assert_eq!(text(1.0, -m * (1.0 + 7.0 * f64::EPSILON)), "1-0i");
        assert_eq!(text(0.0, 1.0 + f64::EPSILON), "1i");
        assert_eq!(text(3.0, -1.0 - f64::EPSILON), "3-1i");
        assert_eq!(text(1.0 + 2f64.powi(-15), 0.0), "1.00003051757813");
        assert_eq!(text(-1E+20, 0.0), "-100000000000000000000");
        assert_eq!(text(1E-19, -1E-20), "0.0000000000000000001-1E-20i");
        assert_eq!(number_to_excel_text(-f64::MAX), Err(crate::value::WorksheetErrorCode::Num));
        assert_eq!(text(f64::MAX - 2f64.powi(971), 0.0), "1.79769313486232E+308");
    }
}
